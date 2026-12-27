// One warp owns one independent LZ4 block. No cross-block references.
// A length of zero selects the original uncompressed block on the host.
using byte = unsigned char;
constexpr unsigned FULL = 0xffffffffu;
constexpr int BLOCK = 65536;

__device__ inline unsigned key(const byte *p) {
    return p[0] | (unsigned(p[1]) << 8) | (unsigned(p[2]) << 16) | (unsigned(p[3]) << 24);
}

__device__ inline int extra(int n) { return n < 15 ? 0 : 1 + (n - 15) / 255; }

__device__ inline void length_bytes(byte *out, int n, int lane) {
    int bytes = extra(n);
    for (int i = lane; i < bytes; i += 32)
        out[i] = i == bytes - 1 ? (n - 15) % 255 : 255;
}

extern "C" __global__ void compress_lz4(const byte *input, byte *output, unsigned *lengths, int total) {
    __shared__ unsigned tables[4][1024];
    int warp = threadIdx.x / 32, lane = threadIdx.x % 32;
    int id = blockIdx.x * 4 + warp;
    int start = id * BLOCK;
    if (start >= total) return;
    const byte *src = input + start;
    byte *dst = output + start;
    int size = min(BLOCK, total - start);
    unsigned *table = tables[warp];
    if (lane == 0) lengths[id] = 0;
    if (size < 13) return;
    for (int i = lane; i < 1024; i += 32) table[i] = 0;
    __syncwarp();

    int anchor = 0, pos = 0, op = 0;
    // LZ4 requires the last match to start at least 12 bytes before the
    // end and at least five trailing literal bytes.
    while (pos <= size - 12) {
        int at = pos + lane;
        bool valid = at <= size - 12;
        unsigned value = valid ? key(src + at) : 0;
        unsigned h = (value * 2654435761u) >> 22;
        int ref = int(table[h]) - 1;
        int first = __ffs(__match_any_sync(FULL, value)) - 1;
        if (first < lane) ref = pos + first;
        bool found = valid && ref >= 0 && ref < at && key(src + ref) == value;
        unsigned matches = __ballot_sync(FULL, found);
        int winner = matches ? __ffs(matches) - 1 : 31;
        __syncwarp();
        if (valid && lane <= winner) atomicMax(&table[h], unsigned(at + 1));
        __syncwarp();
        if (!matches) {
            pos += 32;
            continue;
        }
        ref = __shfl_sync(FULL, ref, winner);
        pos += winner;
        int len = 4;
        for (;;) {
            int k = len + lane;
            unsigned stop = __ballot_sync(FULL, pos + k >= size - 5 || src[pos + k] != src[ref + k]);
            if (stop) {
                len += __ffs(stop) - 1;
                break;
            }
            len += 32;
        }
        int lit = pos - anchor;
        int next = op + 1 + extra(lit) + lit + 2 + extra(len - 4);
        if (next >= size) return;
        if (!lane) dst[op] = (min(lit, 15) << 4) | min(len - 4, 15);
        length_bytes(dst + op + 1, lit, lane);
        op += 1 + extra(lit);
        for (int i = lane; i < lit; i += 32) dst[op + i] = src[anchor + i];
        op += lit;
        if (!lane) {
            dst[op] = (pos - ref) & 255;
            dst[op + 1] = (pos - ref) >> 8;
        }
        length_bytes(dst + op + 2, len - 4, lane);
        op = next;
        anchor = pos += len;
    }
    int lit = size - anchor;
    int final_len = op + 1 + extra(lit) + lit;
    if (final_len >= size) return;
    if (!lane) {
        dst[op] = min(lit, 15) << 4;
        lengths[id] = final_len;
    }
    length_bytes(dst + op + 1, lit, lane);
    op += 1 + extra(lit);
    for (int i = lane; i < lit; i += 32) dst[op + i] = src[anchor + i];
}

// The host already has every raw block. Compact just the compressed payloads
// in block order to avoid transferring incompressible bytes or unused space.
// At most 512 lengths are needed for a 32 MiB batch.
extern "C" __global__ void pack_lz4(const byte *slots, const unsigned *lengths, byte *packed) {
    unsigned id = blockIdx.x, n = lengths[id];
    if (!n) return;
    __shared__ unsigned offset;
    if (threadIdx.x < 32) {
        unsigned sum = 0;
        for (unsigned i = threadIdx.x; i < id; i += 32) sum += lengths[i];
        for (int step = 16; step > 0; step >>= 1)
            sum += __shfl_down_sync(FULL, sum, step);
        if (threadIdx.x == 0) offset = sum;
    }
    __syncthreads();
    for (unsigned i = threadIdx.x; i < n; i += blockDim.x)
        packed[offset + i] = slots[id * BLOCK + i];
}

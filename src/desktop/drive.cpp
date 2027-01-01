// Windows filesystem adapter. The archive handle, decoder and cache live in Rust.
// Resolve WinFsp only when mounting, from its machine-wide install directory.
#define NOMINMAX
#include <winfsp/winfsp.h>
#include <sddl.h>
#include <atomic>
#include <map>
#include <memory>
#include <string_view>
#include <string>

using Name = std::wstring_view;
struct IgnoreCase {
    using is_transparent = void;
    bool operator()(Name a, Name b) const {
        return CompareStringOrdinal(a.data(), (int)a.size(), b.data(), (int)b.size(), TRUE) == CSTR_LESS_THAN;
    }
};

struct Node {
    std::map<std::wstring, Node, IgnoreCase> children;
    Node *parent = nullptr;
    FSP_FSCTL_FILE_INFO info{};
    size_t member = SIZE_MAX;
    bool defined = false;

    bool directory() const { return (info.FileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0; }
};

using Reader = int (*)(void *, size_t, UINT64, void *, ULONG, PULONG);

struct Drive {
    HMODULE dll = nullptr;
    FSP_FILE_SYSTEM *fs = nullptr;
    FSP_FILE_SYSTEM_INTERFACE ops{};
    PSECURITY_DESCRIPTOR security = nullptr;
    void *reader;
    Reader read;
    Node root;
    UINT64 nextId = 1, total = 0;
    bool mounted = false, running = false;
    std::atomic<ULONGLONG> last{0};

#define API_FN(name) decltype(&FspFileSystem##name) name = nullptr
    API_FN(Create);
    API_FN(Delete);
    API_FN(SetMountPoint);
    API_FN(RemoveMountPoint);
    API_FN(StartDispatcher);
    API_FN(StopDispatcher);
    API_FN(AddDirInfo);
#undef API_FN

    ~Drive() {
        if (running) StopDispatcher(fs);
        if (mounted) RemoveMountPoint(fs);
        if (fs) Delete(fs);
        if (security) LocalFree(security);
        if (dll) FreeLibrary(dll);
    }

    bool load() {
        WCHAR path[MAX_PATH]{};
        DWORD size = sizeof path;
        if (RegGetValueW(HKEY_LOCAL_MACHINE, L"SOFTWARE\\WinFsp", L"InstallDir",
                RRF_RT_REG_SZ | RRF_SUBKEY_WOW6432KEY, nullptr, path, &size) != ERROR_SUCCESS ||
            wcscat_s(path, L"\\bin\\winfsp-x64.dll") != 0)
            return false;
        dll = LoadLibraryExW(path, nullptr, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
        if (!dll) return false;
#define LOAD_FN(name) if (!(name = reinterpret_cast<decltype(name)>(GetProcAddress(dll, "FspFileSystem" #name)))) return false
        LOAD_FN(Create);
        LOAD_FN(Delete);
        LOAD_FN(SetMountPoint);
        LOAD_FN(RemoveMountPoint);
        LOAD_FN(StartDispatcher);
        LOAD_FN(StopDispatcher);
        LOAD_FN(AddDirInfo);
#undef LOAD_FN
        return true;
    }

    // The same read/traverse ACL applies to every entry, including the root.
    bool owner_acl() {
        HANDLE token;
        if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return false;
        alignas(TOKEN_USER) BYTE buf[sizeof(TOKEN_USER) + SECURITY_MAX_SID_SIZE];
        DWORD bytes;
        BOOL ok = GetTokenInformation(token, TokenUser, buf, sizeof buf, &bytes);
        CloseHandle(token);
        LPWSTR sid = nullptr;
        if (!ok || !ConvertSidToStringSidW(reinterpret_cast<TOKEN_USER *>(buf)->User.Sid, &sid))
            return false;
        WCHAR sddl[512];
        int n = swprintf_s(sddl, L"O:%sG:SYD:P(A;;FRFX;;;%s)", sid, sid);
        LocalFree(sid);
        return n > 0 && ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl, SDDL_REVISION_1, &security, nullptr);
    }

    Node *lookup(Name path) {
        Node *node = &root;
        if (!path.empty() && path.front() == L'\\') path.remove_prefix(1);
        while (!path.empty()) {
            auto end = path.find(L'\\');
            auto it = node->children.find(path.substr(0, end));
            if (it == node->children.end()) return nullptr;
            node = &it->second;
            if (end == Name::npos) break;
            path.remove_prefix(end + 1);
        }
        return node;
    }
};

static Drive &drive(FSP_FILE_SYSTEM *fs) {
    return *static_cast<Drive *>(fs->UserContext);
}

static NTSTATUS volume_info(FSP_FILE_SYSTEM *fs, FSP_FSCTL_VOLUME_INFO *out) {
    *out = {};
    out->TotalSize = drive(fs).total + 4096;
    wcscpy_s(out->VolumeLabel, L"UltraZip BETLOG");
    out->VolumeLabelLength = (UINT16)(wcslen(out->VolumeLabel) * sizeof(WCHAR));
    return STATUS_SUCCESS;
}

static NTSTATUS security(FSP_FILE_SYSTEM *fs, void *, PSECURITY_DESCRIPTOR out, SIZE_T *size) {
    if (!size) return STATUS_SUCCESS;
    auto sd = drive(fs).security;
    auto needed = GetSecurityDescriptorLength(sd);
    auto capacity = *size;
    *size = needed;
    if (capacity < needed) return STATUS_BUFFER_OVERFLOW;
    if (out) memcpy(out, sd, needed);
    return STATUS_SUCCESS;
}

static NTSTATUS by_name(FSP_FILE_SYSTEM *fs, PWSTR name, PUINT32 attrs,
                        PSECURITY_DESCRIPTOR out, SIZE_T *size) {
    Node *node = drive(fs).lookup(name);
    if (!node) return STATUS_OBJECT_NAME_NOT_FOUND;
    if (attrs) *attrs = node->info.FileAttributes;
    return security(fs, node, out, size);
}

static NTSTATUS open_node(FSP_FILE_SYSTEM *fs, PWSTR name, UINT32 options, UINT32,
                          void **handle, FSP_FSCTL_FILE_INFO *out) {
    auto &d = drive(fs);
    Node *node = d.lookup(name);
    if (!node) return STATUS_OBJECT_NAME_NOT_FOUND;
    if ((options & FILE_DIRECTORY_FILE) && !node->directory()) return STATUS_NOT_A_DIRECTORY;
    if ((options & FILE_NON_DIRECTORY_FILE) && node->directory()) return STATUS_FILE_IS_A_DIRECTORY;
    d.last = GetTickCount64();
    *handle = node;
    *out = node->info;
    return STATUS_SUCCESS;
}

static NTSTATUS file_info(FSP_FILE_SYSTEM *, void *handle, FSP_FSCTL_FILE_INFO *out) {
    *out = static_cast<Node *>(handle)->info;
    return STATUS_SUCCESS;
}

static NTSTATUS read_file(FSP_FILE_SYSTEM *fs, void *handle, void *buf, UINT64 offset,
                          ULONG length, PULONG transferred) {
    auto &d = drive(fs);
    Node *node = static_cast<Node *>(handle);
    *transferred = 0;
    if (node->directory()) return STATUS_FILE_IS_A_DIRECTORY;
    if (!length) return STATUS_SUCCESS;
    if (offset >= node->info.FileSize) return STATUS_END_OF_FILE;
    d.last = GetTickCount64();
    return d.read(d.reader, node->member, offset, buf, length, transferred)
        ? STATUS_SUCCESS : STATUS_DATA_ERROR;
}

static NTSTATUS list_files(FSP_FILE_SYSTEM *fs, void *handle, PWSTR, PWSTR marker,
                           void *buf, ULONG length, PULONG transferred) {
    auto &d = drive(fs);
    auto node = static_cast<Node *>(handle);
    *transferred = 0;
    if (!node->directory()) return STATUS_NOT_A_DIRECTORY;
    d.last = GetTickCount64();
    auto emit = [&](Name name, const Node &entry) {
        alignas(FSP_FSCTL_DIR_INFO) BYTE bytes[sizeof(FSP_FSCTL_DIR_INFO) + 510]{};
        auto info = reinterpret_cast<FSP_FSCTL_DIR_INFO *>(bytes);
        auto len = name.size() * sizeof(WCHAR);
        info->Size = (UINT16)(sizeof(*info) + len);
        info->FileInfo = entry.info;
        memcpy(info->FileNameBuf, name.data(), len);
        return d.AddDirInfo(info, buf, length, transferred);
    };
    if (node->parent) {
        if (!marker && !emit(L".", *node)) return STATUS_SUCCESS;
        if (!marker || !wcscmp(marker, L".")) {
            if (!emit(L"..", *node->parent)) return STATUS_SUCCESS;
            marker = nullptr;
        } else if (!wcscmp(marker, L"..")) marker = nullptr;
    }
    auto &children = node->children;
    auto it = marker ? children.upper_bound(Name(marker)) : children.begin();
    for (; it != children.end(); ++it)
        if (!emit(it->first, it->second)) return STATUS_SUCCESS;
    d.AddDirInfo(nullptr, buf, length, transferred);
    return STATUS_SUCCESS;
}

extern "C" Drive *uz_drive_new(void *reader, Reader read) noexcept {
    auto d = std::unique_ptr<Drive>(new (std::nothrow) Drive);
    if (!d || !d->load()) return nullptr;
    d->reader = reader;
    d->read = read;
    d->root.info.FileAttributes = FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_READONLY;
    d->root.info.IndexNumber = d->nextId++;
    return d.release();
}

// Called only during construction. Node addresses remain stable until the
// dispatcher has joined. The namespace is immutable after startup.
extern "C" int uz_drive_add(Drive *d, size_t index, const WCHAR *name, size_t len,
                            int directory, UINT64 size, UINT64 time) noexcept {
    try {
        Name path(name, len);
        Node *node = &d->root;
        if (path.empty()) return 0;
        while (!path.empty()) {
            auto end = path.find(L'/');
            auto part = path.substr(0, end);
            if (part.empty() || part.size() > 255 || !node->directory()) return 0;
            auto [it, created] = node->children.try_emplace(std::wstring(part));
            auto &child = it->second;
            if (created) {
                if (d->nextId > 1000001) return 0;
                child.parent = node;
                child.info.IndexNumber = d->nextId++;
                child.info.FileAttributes = FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_READONLY;
            } else if (part != it->first) return 0;
            node = &child;
            if (end == Name::npos) break;
            path.remove_prefix(end + 1);
        }
        if (node->defined || (!directory && !node->children.empty())) return 0;
        node->defined = true;
        node->member = index;
        auto &f = node->info;
        f.FileAttributes = FILE_ATTRIBUTE_READONLY | (directory ? FILE_ATTRIBUTE_DIRECTORY : 0);
        f.FileSize = size;
        f.AllocationSize = (size + 4095) & ~4095ULL;
        f.CreationTime = f.LastWriteTime = f.ChangeTime = f.LastAccessTime = time;
        d->total += f.AllocationSize;
        return 1;
    } catch (...) { return 0; }
}

extern "C" NTSTATUS uz_drive_start(Drive *d, WCHAR *letter) noexcept {
    if (!d->owner_acl()) return STATUS_ACCESS_DENIED;
    auto &ops = d->ops;
    ops.GetVolumeInfo = volume_info;
    ops.GetSecurityByName = by_name;
    ops.GetSecurity = security;
    // WinFsp requires all three handlers even to open existing files.
    ops.Create = [](FSP_FILE_SYSTEM *, PWSTR, UINT32, UINT32, UINT32,
                    PSECURITY_DESCRIPTOR, UINT64, void **, FSP_FSCTL_FILE_INFO *) -> NTSTATUS {
        return STATUS_MEDIA_WRITE_PROTECTED;
    };
    ops.Overwrite = [](FSP_FILE_SYSTEM *, void *, UINT32, BOOLEAN, UINT64,
                       FSP_FSCTL_FILE_INFO *) -> NTSTATUS {
        return STATUS_MEDIA_WRITE_PROTECTED;
    };
    ops.Open = open_node;
    ops.GetFileInfo = file_info;
    ops.Read = read_file;
    ops.ReadDirectory = list_files;
    FSP_FSCTL_VOLUME_PARAMS params{};
    params.Version = sizeof(params);
    params.SectorSize = 512;
    params.SectorsPerAllocationUnit = 8;
    params.MaxComponentLength = 510;
    params.FileInfoTimeout = 1000;
    params.ReadOnlyVolume = params.UnicodeOnDisk = params.CasePreservedNames = params.PersistentAcls = 1;
    params.VolumeSerialNumber = GetTickCount();
    wcscpy_s(params.FileSystemName, L"BETLOG");
    WCHAR device[] = L"" FSP_FSCTL_DISK_DEVICE_NAME;
    NTSTATUS status = d->Create(device, &params, &ops, &d->fs);
    if (!NT_SUCCESS(status)) return status;
    d->fs->UserContext = d;
    status = d->SetMountPoint(d->fs, nullptr);
    if (!NT_SUCCESS(status)) return status;
    d->mounted = true;
    *letter = d->fs->MountPoint[0];
    d->last = GetTickCount64();
    status = d->StartDispatcher(d->fs, 4);
    d->running = NT_SUCCESS(status);
    return status;
}

extern "C" UINT64 uz_drive_idle(const Drive *d) noexcept {
    auto last = d->last.load();
    return GetTickCount64() - last;
}

extern "C" void uz_drive_free(Drive *d) noexcept { delete d; }

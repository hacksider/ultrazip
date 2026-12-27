use super::*;
use cab::{Cabinet, CabinetBuilder, CompressionType};
use std::io::BufReader;

pub(super) fn prepare(sources: &mut Vec<Source>) -> Result<()> {
    // CAB has no directory records. WalkDir emits each directory before its
    // descendants, so an empty folder can be detected without a second walk.
    for (i, source) in sources.iter().enumerate() {
        if source.entry.directory {
            let prefix = format!("{}/", source.entry.name);
            ensure!(
                sources
                    .get(i + 1)
                    .is_some_and(|next| next.entry.name.starts_with(&prefix)),
                "CAB cannot preserve empty folders. Choose ZIP, RAR or 7z to include {}",
                source.entry.name
            );
        } else {
            ensure!(
                source.entry.name.len() <= 255,
                "CAB paths must fit in 255 bytes"
            );
            ensure!(
                source.size() <= 0x7fff_8000,
                "File exceeds the CAB size limit"
            );
        }
    }
    sources.retain(|s| !s.entry.directory);
    // The final three folder indexes are reserved for spanning cabinets.
    ensure!(sources.len() <= 0xfffd, "Too many files for one CAB");
    Ok(())
}

pub(super) fn create(job: &Job, sources: &[Source], out: &mut Output) -> Result<()> {
    let mut builder = CabinetBuilder::new();
    for source in sources {
        // CAB folders are codec groups. Separate groups make random access
        // independent of the preceding files, including for external readers.
        let folder = builder.add_folder(CompressionType::MsZip);
        let file = folder.add_file(source.entry.name.replace('/', "\\"));
        if let Ok(modified) = source.metadata.modified() {
            let dt = time::OffsetDateTime::from(modified);
            file.set_datetime(time::PrimitiveDateTime::new(dt.date(), dt.time()));
        }
    }
    let mut writer = builder.build(out)?;
    for source in sources {
        let mut dest = writer.next_file()?.context("Missing CAB file record")?;
        copy(&mut source.open(job)?, &mut dest)?;
    }
    writer.finish()?;
    Ok(())
}

pub(super) fn read(path: &Path, out: &mut Contents) -> Result<()> {
    let mut cabinet = Cabinet::new(BufReader::with_capacity(BUFFER, File::open(path)?))?;
    let mut members = Vec::new();
    for folder in cabinet.folder_entries() {
        for file in folder.file_entries() {
            let size = Some(u64::from(file.uncompressed_size()));
            out.add(file.name(), size, false, false)?;
            let modified = file.datetime().map(|t| t.assume_utc().into());
            members.push((file.name().to_owned(), modified));
        }
    }
    if !out.listing() {
        for ((name, modified), entry) in members.into_iter().zip(&out.entries) {
            if out.job.selected(&entry.name) {
                out.job.progress.check()?;
                let mut reader = cabinet.read_file(&name)?;
                out.consume(&entry.name, entry.size, modified, &mut reader)?;
            }
        }
    }
    Ok(())
}

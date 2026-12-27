# UltraZip working preferences

- Start the first application commit at **0.1.0**. The repository's empty initial commit has no app version.
- Make frequent local commits for completed, verified changes. Separate independent requests where practical. Never push without an explicit request.
- Give **every commit** a new application version, including documentation, maintenance, tooling and security commits. Run **python tools/version.py feature** for a feature or **python tools/version.py patch** for a fix or enhancement, then stage the updated files in that same commit.
- Use numeric MAJOR.FEATURE.PATCH without leading zeros. The feature component runs from 0 to 9. Increment it once per new feature and reset the patch to 0. After 2.9.12 the next feature is 3.0.0. Increment only the patch for enhancements, fixes, performance tuning and security changes.
- Keep Cargo.toml, Cargo.lock, the README heading, Windows resources, installer, bundle and release names synchronized. Historical benchmark versions identify the binaries that were actually measured. Verify with **python tools/version.py check --against HEAD** before committing.
- Support daily Windows releases on GitHub only when changes have been made. The release uses the latest committed version. Do not publish releases or change remote settings while performing local work unless asked.

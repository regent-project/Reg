# Release v0.15.0

## What's Changed

### Runbooks run existing scripts, unchanged (regent-sdk 0.37.0)

Updated to regent-sdk v0.37.0 (from v0.35.0).

- **Scripts with their files:** a `Script` action names an `Entrypoint` and
  the files it needs (`Include` / `Exclude`, wildcards, `**` for
  subfolders), with `Args`, `StopOnError: false`, `WorkingDirectory` and
  any interpreter (`!Other { Program: perl }`).
- **Documentation in runbooks:** `Description`, `RunbookUrl` and `Guide`,
  for people; never run.
- **Breaking:** `File` is now `Entrypoint`. Its path cannot leave the
  runbook's folder: `../scripts/x.sh` is refused, move the script or the
  runbook.
- Scripts run in the folder of their files, with the user's own umask.
- Fixed: scripts of 128 KB or more failed on Linux, PowerShell scripts
  starting with `param(...)` failed.
- **Changed behaviour** (regent-sdk 0.36.0): a runbook input without a
  `Default` is now required: a run missing it is refused before anything
  runs. `Required` is accepted and ignored.

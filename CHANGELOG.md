# Release v0.16.0

## What's Changed

### Runbooks use scripts from any folder

- New option `--scripts <DIR>`: the folder that `Entrypoint`, `Include` and
  `Exclude` are relative to, for every runbook. With `--scripts .` from the
  root of a repository, `runbooks/purge-logs.yaml` can run `tools/purge.sh`
  where it is.
- Without it, nothing changes: paths are relative to each runbook's own
  folder.

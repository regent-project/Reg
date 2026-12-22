# Release v0.14.0

## What's Changed

### regent-sdk 0.35.0

Updated to regent-sdk v0.35.0 (from v0.34.0). No change in usage:
`--runbooks`, `--runbook` and `--input` work as in v0.13.0, now through
regent-sdk's inventory (`ConnectedInventory::set_runbooks` /
`run_runbook`) instead of reg's own copy of the connection code.

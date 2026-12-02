# Release v0.11.0

## What's Changed

### Breaking: standard terminology

reg now uses the vocabulary of Kubernetes, PowerShell DSC, Ansible and Puppet.
Old names are **not** accepted any more.

- `-m enforce` is now `-m apply` (`-m assess` and `-m validate` are unchanged).
- Desired-state YAML (formerly "expected state") follows regent-sdk 0.27.0:
  `Privilege: !WithSudo` is now `Become: !Sudo` (`!WithSudoRs` is now `!SudoRs`).
- Inventory YAML: `DefaultConnectionMethod` is now `DefaultConnection`, and a
  host's `HostConnectionMethod` is now `Connection`.
- In JSON logs, the live view's `job` field is now `mode` (`assess` / `apply`).

### Other changes

- Updated to regent-sdk v0.27.0 (from v0.24.1).

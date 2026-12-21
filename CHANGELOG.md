# Release v0.13.0

## What's Changed

### Checks, runbooks and remediation limits (regent-sdk 0.34.0)

Updated to regent-sdk v0.34.0 (from v0.31.2): desired states hold attributes
only; an Apply re-checks what it remediates; new checks (`HttpCheck`,
`TcpCheck`, `CommandCheck`, `ProbeCheck`), `Liveness`, `RestartOn` /
`ReloadOn`, remediation limits (`RemediationLimit`, default 3), and on
Windows `IisAppPool`, `IisSite`, `WindowsFeature`.

**Breaking** (as regent-sdk's clean break): desired states with actions
(`Action:`, `OnChange`, `Always`, `RunOnAssess`, …) or `Exec` are refused.
Use a check whose remediation is a runbook, or `RestartOn` / `ReloadOn`:

```yaml
# before
- Name: migrated
  Detail: !Exec { Cmd: /opt/app/migrate, Creates: /opt/app/.migrated }
# now
- Name: migrated
  Become: !None
  Detail: !CommandCheck { Cmd: test -e /opt/app/.migrated }
  Remediate: !Runbook { Name: migrate }   # runbooks/migrate.yaml runs /opt/app/migrate
```

- **`-r` / `--runbooks DIR`:** the runbooks (`*.yaml`, `*.yml`, script
  files next to them) the desired state's attributes may name.
- **`--runbook NAME` with `--input NAME=VALUE`:** runs one runbook on its own
  on every host of the inventory (`-m apply`, no `--state`); values are read
  as YAML (numbers, booleans, lists). reg exits with a failure status when
  the runbook failed on a host.
- **`-m validate` checks a `--runbooks` folder** too.
- `From: Runner` runbooks run on the machine running reg.
- Live view: re-checks, runbooks and their actions, remediation limits
  reached. The summary names attributes left unremediated (limit reached,
  runbook refused or failed).

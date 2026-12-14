# Release v0.12.0

## What's Changed

### Breaking: `Command` is an action (regent-sdk 0.31.0)

A desired state now holds **attributes** (checked, they make the compliance
state) and **actions** (side effects with no check, such as Puppet's `exec` or
Ansible's handlers). `Command` is no longer an attribute:

```yaml
Attributes:
  - Name: nginx config
    Detail: !LineInFile
      ...
  - Name: reload nginx          # runs when an earlier attribute was remediated
    Action: !Service
      Name: nginx
      Do: Reload
  - Name: uptime                # runs at every Apply
    Always: true
    Action: !Command
      Cmd: uptime
```

- An action runs at an Apply when an attribute before it was remediated
  (`OnChange: [names]`, or any earlier attribute by default), or every time
  with `Always: true`. During an Assess it does not run unless it has
  `RunOnAssess: true`; the output says it "would run".
- A failing action never changes the compliance state. It is logged
  ("Action failed") and printed in the live view. `IgnoreErrors: true`
  silences it.
- For a command guarded by a check, use the new `Exec` attribute:
  `Detail: !Exec { Cmd: ..., Unless: ... }` (or `Creates: <path>`).
- A desired state with `Detail: !Command` is refused, with a message
  saying what to write instead.

### Other changes

- Updated to regent-sdk v0.31.1 (from v0.27.0).
- Fix: a `LineInFile` `!Absent` removing a line from the middle of a file
  no longer reports a failed remediation although the line was deleted.
- *Partially assessed* hosts (an Ansible check that could not check every
  task) are logged as such.

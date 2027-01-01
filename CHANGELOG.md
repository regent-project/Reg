# Release v0.17.0

## What's Changed

### Faster, above all on distant hosts (regent-sdk 0.38.0)

The read-only commands of most attributes are sent to a host together. Same
verdicts, same live view. Time to assess a compliant host with 53 attributes:

| Network round trip | Before | Now |
|---|---|---|
| 1 ms | 2.3 s | 0.7 s |
| 10 ms | 4.6 s | 0.9 s |
| 50 ms | 15.7 s | 2.0 s |

On by default. `AnswerPool: null` on a host of the inventory turns it off.

### Security

- **SSH with a `sudo` password:** the password was in the command line, which
  every user of the host can read. It is now sent on the command's standard
  input. Hosts reached over SSHOQ still get it the former way.

### Fixed

- **`Service` with `Enabled: false`** disabled the service, then enabled it
  again.
- `LineInFile` gets 5 seconds by default (was 1): on a slow network, it failed
  the whole Assess.

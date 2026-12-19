# Release v0.12.1

## What's Changed

Updated to regent-sdk v0.31.2 (from v0.31.1):

- `Apt` `SystemUpToDate`: its remediation names the packages it upgrades,
  shown when an Apply runs it ("-> remediation: Upgrade 4 package(s): dpkg,
  login, perl-base, passwd").
- `Become: !Sudo` on hosts reached over SSH or SSHOQ **with a password**:
  every privileged command failed (sudo was not given the password). It
  works now; hosts reached with an SSH key still need passwordless sudo.
- When sudo refuses to run a command, attributes report sudo's own message
  instead of a missing command ("Service management commands (systemctl)
  are not available").
- `Apt` `SystemUpToDate` now checks for updates with the attribute's
  `Become`: the assessment failed with "Permission denied" unless the login
  user was root.
- Attributes that read the host without `Become` while their remediation
  wrote with it are fixed: `LineInFile` on a file only root can read (never
  compliant, the line appended again at every Apply), `Cron` (the crontab
  of the wrong user read: rewritten at every Apply), `AptRepo` / `DnfRepo`
  with a repository file only root can read, `Ollama`, `Onnx`.
- `AptRepo` writes `/etc/apt/sources.list.d/<Filename>.list` or
  `.sources` as documented (it wrote a file named `Filename` in the login
  user's home directory, never read by apt). Switching a repository's
  format removes the other file; `Absent` removes both.
  `CacheUpToDate: true` no longer keeps it non-compliant. A `Filename` with
  the extension, or `Present` without `Format`, is now refused.

After upgrading, hosts where an `AptRepo` attribute already ran keep a
stray file `Filename` in the login user's home directory: remove it.

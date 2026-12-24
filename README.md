# Reg : a lightweight CLI automation tool

> A lightning-fast, single-binary infrastructure automation and configuration tool built on top of [regent-sdk](https://github.com/regent-project/regent-sdk).



## Overview

**RegRunner** is an all-in-one lightweight 🤖 automation and configuration tool written in 🦀 Rust and powered by [`regent-sdk`](https://github.com/regent-project/regent-sdk). Usage is as simple as possible. Write an inventory file and a desired state file using YAML, and run it using **reg**.


## Installation

For now installation is only available as local build ([Rust required](https://rust-lang.org/tools/install/))

```bash
git clone https://github.com/regent-project/reg
cargo install --path reg
```

## Usage

```bash
# Help
reg -h
# Assess compliance
reg -i /path/to/inventory.yaml -s /path/to/desired_state_description.yaml -m assess 
# Apply the desired state
reg -i /path/to/inventory.yaml -s /path/to/desired_state_description.yaml -m apply 
# Validate the inventory and/or the desired state description (YAML syntax and deserialization) without doing anything else
reg -i /path/to/inventory.yaml -m validate
reg -i /path/to/inventory.yaml -s /path/to/desired_state_description.yaml -m validate
reg -r /path/to/runbooks/ -m validate
# Same as assess/apply, without the live view
reg -i /path/to/inventory.yaml -s /path/to/desired_state_description.yaml -m apply --no-live
# JSON logs (one flat JSON object per line, live view included) for a log database
reg -i /path/to/inventory.yaml -s /path/to/desired_state_description.yaml -m apply --log-format json
```

See [`examples/`](examples/) for ready-to-adapt inventories and desired states:
configuration management (server baseline), application deployment and patching.

### Runbooks

A desired state holds attributes only; what an attribute cannot fix by itself
(restart a hung application, run a migration) is a **runbook**: a list of
actions (commands, scripts, service actions, HTTP calls) whose success is their
exit code. An attribute names one as its remediation, and the Apply checks the
attribute again afterwards:

```yaml
# desired_state.yaml
Attributes:
  - Name: myapp answers
    Become: !None
    Detail: !HttpCheck { Url: http://localhost:8080/health }
    Remediate: !Runbook { Name: restart-myapp }
```

```yaml
# runbooks/restart-myapp.yaml
Name: restart-myapp
From: Host
Actions:
  - Become: !Sudo
    Detail: !Service { Name: myapp, Do: Restart }
```

```bash
# runbooks named by the desired state come from --runbooks
reg -i inventory.yaml -s desired_state.yaml -r runbooks/ -m apply
# run one runbook on its own on every host of the inventory, with its inputs
reg -i inventory.yaml -r runbooks/ --runbook restart-myapp -m apply
reg -i inventory.yaml -r runbooks/ --runbook rotate-logs --input keep=7 --input dir=/var/log/myapp -m apply
```

`--input` values are read as YAML (`7` is a number, `true` a boolean, `[a, b]`
a list); a runbook's declared inputs are checked before it runs. Runbooks
`From: Runner` run on the machine running reg. A runbook run exits with a
failure status when the runbook failed on any host.

An existing script runs unchanged, with the files it needs:

```yaml
# runbooks/purge-logs.yaml
Name: purge-logs
Description: Delete old application logs
RunbookUrl: https://wiki.example.com/purge-logs   # for people: never run
From: Host
Actions:
  - Detail: !Script
      Interpreter: Bash               # Sh, Python, Pwsh, !Other { Program: perl }...
      Entrypoint: purge.sh
      Include: ['lib/**', 'config/*.txt']
      Exclude: ['*_test.sh']
      Args: ['--days', '7']
      StopOnError: false              # the script's own exit code decides
```

Paths are relative to the runbook's folder and cannot leave it (no `..`).
When the scripts live elsewhere, give the folder they are relative to with
`--scripts`, e.g. the root of your repository for `Entrypoint: tools/purge.sh`:

```bash
reg -i inventory.yaml -r runbooks/ --scripts . --runbook purge-logs -m apply
```

Symbolic links are refused, and an `Include` matching
nothing is an error. The host needs the interpreter: nothing is installed.

### Live view

While assessing or enforcing, **reg** shows what each host is doing as it happens: the
attribute being assessed, the remediations being applied, the commands they run and
their output, line by line, while the commands are running:

```
[web1] ==> attribute #1: nginx is installed
[web1]     not compliant (1 remediation)
[web1]     -> remediation: ...
[web1]     $ apt-get install -y nginx
[web1]     | Reading package lists...
[web1]     | Setting up nginx (1.26.0-1) ...
[web1]     exit 0
[web1]     remediation succeeded
```

Commands are shown without the privilege escalation wrapper (the sudo/su password never
appears), and every secret value used during the run is replaced by `********`.
Colours are used when the output is a terminal (disable them with `NO_COLOR=1`). Use
`--no-live` to get only the logs and the final result.

### Logs

The log level is set with `RUST_LOG` (default `info`). Logs never slow a run down: they
are written by a separate thread, and if the output cannot keep up, lines are dropped
and **reg** reports how many at the end.

With `--log-format json`, every line is one flat JSON object, ready for Grafana Loki,
Elasticsearch, etc. The live view then goes into the logs instead of being printed:
each event of a host's run carries `run_id` (one run of one host), `host_id`, `job`
(`assess` / `reach`), `seq` (its position in the run), `event`, the attribute and, for
commands, `exec_id`, `command`, `stream` and `line`. The other logs of the run carry
`run_id` and `host_id` too. To rebuild the live view of a run in Loki (adapt the
stream selector to the labels your log collector sets):

```logql
{service_name="reg"} | json | host_id="web1" | run_id="7F3C0A19B2D4E6F8" | target=~"regent_sdk::live.*"
  | line_format "{{.seq}} {{.event}} {{.command}}{{.line}}"
```

Command output lines are under the target `regent_sdk::live::output`: to keep only the
steps, use `RUST_LOG=info,regent_sdk::live::output=off`.

# BUG-138 — Swarm rejected a healthy Mom PC node

Card `mxqmg6yn-6c-km4ihr`. Date: 2026-12-16.

## Symptom

Desktop Settings → Swarm showed `Mom PC` green and online, but
`tools.swarm.delegate({ node: "Mom PC", ... })` failed with
`Node MOM PC is not a Swarm node` (job `job_mxql0bef4iid4c`, recorded on the
T-0555 card comment `mxql1s7l-60-4k0sym`).

## Diagnosis

- The running OpenCode Desktop main process had started on Dec 14 with a
  pre-v6 Swarm plugin bundle.
- The veyra-core checkout was reset to `origin/main` at 16:18 on Dec 16, so the
  on-disk Swarm plugin source was v6 while the GUI main process still ran the
  old executor.
- A renderer reload and `POST /api/location/reload` left the old GUI main
  executor in place.
- A clean OpenCode Desktop restart (new main PID 32508) loaded consistent v6
  code. The probe job `job_mxqop5um3krax9` then completed on the remote host
  `MintLinux-OptiPlex-7040`.

No PDFXI source change was involved; the defect was a stale desktop process
after updating the Swarm plugin, not a bad node configuration.

## Evidence

- Probe job `job_mxqop5um3krax9`: completed on `MintLinux-OptiPlex-7040`.
- Discovery job `job_mxqoqvnkuc1u11` and Linux test jobs
  `job_mxqp58m55ylenq` / `job_mxqqiai8jrv6wx` ran on Mom PC after the restart.
- Node URL from Desktop Settings:
  `https://ddbefcaad0144093.zw6rv7dyxgfp.opentunnel.xyz`; no credentials or
  secrets copied.

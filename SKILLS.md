# AnovaHear workflows for AI assistants

Read [AGENTS.md](AGENTS.md) for project rules. This index points to three repository workflows. An assistant can load the matching `SKILL.md` or follow its steps as ordinary Markdown. Use the example prompts below only when the user requests the corresponding work.

| Task | Workflow | Expected result |
| --- | --- | --- |
| Assess progress, plan a milestone or implement a requested slice | [anovahear-milestone](.agents/skills/anovahear-milestone/SKILL.md) | An evidence map for the exit criteria, plus changes only when requested |
| Compare DSP behavior or investigate an audio regression | [anovahear-dsp-validation](.agents/skills/anovahear-dsp-validation/SKILL.md) | Reproducible fixtures, metrics with units, limitations and a decision |
| Review real-time code, the Rust/C++ boundary or an embedded port | [anovahear-audio-review](.agents/skills/anovahear-audio-review/SKILL.md) | Prioritized findings, failure paths and the smallest tests that expose them |

## Choosing a workflow

For a milestone touching signal processing, identify the requested deliverables first, then use the DSP workflow for the comparison. Add the audio review when the change affects a callback, an ABI, a device route or hardware. A planning or review request can end with findings and recommendations without editing files.

## Ready-to-use prompts

### Start M0

> Implement M0 in AnovaHear using AGENTS.md, docs/M0.md and the M0 exit criteria. Build the portable Rust core and a real C++17 caller. Exercise deterministic bypass and failure cases, add reproducible host checks and cross-compile the core for `thumbv7em-none-eabihf`. Stay within M0. Report commands, results, missing target coverage and the next unverified criterion.

### Assess a milestone

> Assess M4 without making changes. Map each exit criterion to code, fixtures and results. Separate evidence of frequency movement from any claim about speech recognition. Identify the smallest missing comparison.

### Investigate a regression

> A tone changes amplitude at a block boundary. Reproduce it with a generated fixture, compare 48-frame and 96-frame runs, isolate state carry-over from initial delay, and propose a regression test. Keep physical output disabled.

### Review a port

> Review this embedded audio diff. Trace ownership from DMA completion to output. Check timing, cache coherency, mute on failure and recovery. Distinguish cross-compile evidence from observations on hardware. Return findings first.

## Maintenance

Keep workflow steps beside their `SKILL.md` front matter, milestone state in [MILESTONES.md](docs/MILESTONES.md), and numerical targets in [VALIDATION.md](docs/VALIDATION.md). Update this index when adding or renaming a workflow.

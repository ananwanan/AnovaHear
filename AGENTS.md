# AnovaHear agent instructions

These instructions apply across this repository. Keep checked-in documentation, code comments, identifiers, commit messages and review templates in English. Reply to the person requesting the work in their preferred language.

## Start with the task

1. Read [README.md](README.md) and the relevant entry in [the milestone register](docs/MILESTONES.md). Check the current tree, branch and local changes. Preserve work outside the requested scope.
2. Distinguish assessment, documentation, implementation and review. A request for a plan calls for a plan. For implementation, work on the requested milestone and verify its exit criteria. Keep unrelated work for a separate change.
3. Read [the architecture](docs/ARCHITECTURE.md) for code boundaries and [the validation protocol](docs/VALIDATION.md) for evidence. Use [SKILLS.md](SKILLS.md) to choose the relevant workflow. Read the [M0 brief](docs/M0.md) for the first implementation.
4. Treat proposed paths, toolchains and budgets as design choices until the tree and measurements support them. If the implementation diverges, explain the discrepancy and update affected documentation in scope.

## Preserve the audio contract

- Keep the portable stateful DSP in Rust. Keep C++17, operating system APIs and vendor interfaces behind adapters. Use a small C ABI with explicit ownership, lengths, units, layout, lifetime and error behavior.
- Document the safety invariants at every unsafe boundary. Test malformed input and channel isolation. Never allow a panic or exception to cross the ABI.
- Keep the audio path bounded and allocation-free. Prepare changes off the callback thread. Check worst observed execution time independently of signal delay.
- Preserve a deterministic reference path and a way to disable new processing. Physical output protection and mute apply even when processing is bypassed.
- Treat optional models as removable components. Disclose tensor shapes, buffering, resource needs, provenance and behavior when unavailable.

## Protect people and data

Use generated or appropriately licensed fixtures. Never commit personal audiograms, voice recordings, transcripts, private identifiers or secrets. Keep raw audio out of logs and remote services. Use isolated bench loads for experimental output. Do not derive personal settings, authorize listening trials or claim clinical benefit from software tests.

## Verify the change

- **Documentation.** Check relative links, fragment identifiers, filename case, Markdown tables, duplicate status claims and privacy. Run `git diff --check` for working changes and `git diff --cached --check` for staged changes. Include new files in the review.
- **Code.** Inspect the manifests and CI for actual commands. Run the relevant formatting, lint, unit, integration and target checks. When adding the first build, document and run its commands from a clean checkout.
- **Hardware.** Report host tests, cross-compilation, simulation and physical board results separately. Record unavailable hardware or missing fixtures as unverified.
- **Milestones.** Update status only with evidence. List failed, blocked and untested criteria individually. Keep the license intact.

## Handoff

Summarize the changed behavior and affected files, commands and results, remaining risks and next test. For reviews, lead with concrete findings, severity, file locations and reproduction steps. Report only checks that actually ran.

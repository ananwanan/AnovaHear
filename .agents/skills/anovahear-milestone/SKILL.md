---
name: anovahear-milestone
description: Plan, assess or implement an AnovaHear milestone. Use for M0 through M12, remaining-work requests, acceptance audits and next-task prompts.
---

# Work from milestone evidence

1. Read the [agent instructions](../../../AGENTS.md) and the requested section of the [milestone register](../../../docs/MILESTONES.md). For M0, load the [engineering brief](../../../docs/M0.md). If asked for the next step, find the earliest unresolved dependency in the current tree.
2. Identify the requested mode. For assessment, inspect and report. For a prompt, write a self-contained task with scope, exclusions and checks. For implementation, make and verify the requested changes.
3. Break the exit criteria into observable results. For each, identify a test, artifact or reproducible observation. Classify current evidence as passed, failed, blocked or unverified. Treat a missing implementation as work remaining.
4. For implementation, select the smallest end-to-end change that resolves a gap. Preserve the reference behavior and add the relevant failure case. Continue through the requested scope. Defer unrelated work.
5. Run checks supported by the checkout. Separate host, cross-target, simulated and board results. Record failed commands and the smallest remaining action for each blocker.
6. On a requested update, change status only when the evidence supports it. Link a revision, run or sanitized report and keep the index and details consistent.

Return a concise table with criterion, evidence, result and next action. Identify the first unresolved dependency. When the user asks for a task prompt, include exact known paths and commands and label proposed ones.

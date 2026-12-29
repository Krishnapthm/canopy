---
title: why canopy
description: What canopy is for, what it builds on, how early it is and what is planned.
---

canopy is an open source Mac app for running coding agents: one canvas where you see the agents and what they work on. It adds to the agent, subscription and terminal tools you already use, and does not replace them.

## what changed about writing software

Writing code is no longer the hard part. What is left for you is owning what your agents do:

- setting up where they work
- saying what you want
- knowing that the result is right

<!-- gap: why the maintainer started canopy, in their own words -->

## why it is one canvas

Owning the work takes seeing all of it: the agents, the app they build, its files, a browser and a simulator. A tab for each hides all but one. canopy puts them as [panes](panes) on an open canvas, where you arrange them side by side and [wire](wiring) an agent to what it works on.

## what canopy builds on

- **Your agent.** Claude Code, Codex and other [agent CLIs](agents) run as you installed them, with your own login and subscription.
- **Your terminal programs.** They run in real terminals, kept by [herdr-core](https://herdr.dev/core), a separate background program. canopy itself is a fork of [herdr-app](https://github.com/herdrdev/herdr-app).
- **Your Mac.** [Dictation](voice) can use the speech engine in macOS, so your audio stays on the Mac.

## how early is it

canopy is an early version made in the open. Some things break, and feedback shapes what comes next. Report a problem as a [bug](troubleshooting#reporting-a-bug), or talk in [Discussions](https://github.com/Krishnapthm/canopy/discussions).

## what is planned

These are plans, not features you can use yet.

- Android
- 3D, beyond the scenes an agent can already draw as a [visual](visuals)
- several monitors

<!-- gap: what each plan means and in what order -->

# Defend Your Diff

## The idea

Defend Your Diff is a voice-first comprehension check for AI-assisted code changes. Before a push, it asks two or three questions about the behavior of the actual outgoing diff. The developer answers aloud or types. If an answer misses a material point, the developer can revisit the code and retry. TinyASR handles speech recognition on the developer's machine.

Defend Your Diff plugs into both Git and your coding agent. The agent hook pauses an agent-initiated push for a human review. If you push from the terminal, the Git hook starts your configured agent in headless mode to run the same review. This reuses the coding agent you already have set up.

## The problem worth marketing

AI coding agents can produce changes faster than developers can understand them. The person shipping the change still owns its behavior and needs to be able to explain it during review or an incident. Passing tests leave room for missed boundary conditions, assumptions, and failure paths.

The audience is developers and engineering leads adopting coding agents. The promise is to catch gaps in understanding before review. In conversation, “AI slop” names the frustration. In demos, show the concrete gap, such as a plausible implementation returning the wrong result on empty input. Claims about preventing production defects require pilot evidence.

For a public portfolio, use the project to show product judgment and practical implementation. A build update can show why Git ref handling matters or how TinyASR handles technical vocabulary. The launch can show a real failed answer, a fix, and a successful retry. Share timings and limitations after measuring them.

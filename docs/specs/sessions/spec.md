# Conversations he can start, find and continue

Status: active
Resume here: 01 is live since 2026-12-31; Darren tries it by voice and confirms C1 and C2. 02 (the Conversations page) is not written.

## Problem Statement

Darren, 2026-12-30, after Jarvis repeated an empty promise from earlier in the same talk: "there needs to be some session management in jarvis?" Today a conversation ends after 30 minutes of quiet (fast-memory 09) or with a typed `/reset`. He cannot end one by voice, and cannot see or continue an old one.

## User Stories

1. As Darren, I want to say "new conversation", so that Jarvis stops repeating himself.
2. As Darren, I want to see my past conversations and continue one.
3. As Darren, I want a named session, such as "Korea trip", that keeps its own plan.

## Decisions (proposed by Claude, for him to confirm)

| ID | Decision |
| --- | --- |
| C1 | "New conversation" and "start over" do exactly what `/reset` does. Facts, memories and timers stay. He says one short line. |
| C2 | A button in the menu does the same. |
| C3 | The list reads the archive that is already there (`sessions`, `turns`), so nothing new is stored for it. |
| C4 | Continuing one brings back its last exchanges, within the limits the history has today. |
| C5 | Named sessions belong to `planners`: a planner's plan and its talk are one thing. |

## Tickets

| | Ticket | Needs |
| --- | --- | --- |
| 01 | [Start a new conversation by voice](issues/01-new-conversation-by-voice.md) | web-search 03 joined (same files) |
| 02 | The Conversations page, and continuing one. Not written | 01 |
| 03 | Named sessions. With `planners` 03 | 02 |

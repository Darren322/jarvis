# 20: A face for the Orb

Status: done (live on the 8 GB Pi; Darren, 2026-12-29: "the ui works well")
Stories: none yet (Darren, 2026-12-29: "i just want more personality in the ui uk? cute mascot etc.")
Blocked by: nothing
Assignee: Claude (2026-12-29)
Owns: `ui/src/orb/`, `ui/src/panels/Screen.tsx`, `ui/tests/orb/`
Traces to: D5 (the look, no text), D11 (resources)

**What to build:** the Orb gets eyes and a mouth of light. Darren chose this over a separate small robot after playing with both prototypes ("i think A looks cute haha"; `notes/orb-face-prototype/` on the Mac).

- The face follows what Jarvis already sends: listening, transcribing, thinking, speaking (the mouth moves with the voice) and offline (asleep). After an answer it is pleased for a moment.
- An ended timer alarms it until the timer is tapped away.
- Left alone it blinks, glances around and does something small every 1 to 2 minutes by day. After 4 minutes it is bored. At night (22:00 to 7:00) it sleeps after 1 minute and does nothing by itself.
- It looks at a touch anywhere on the screen.
- One tap talks to Jarvis, as before. Taps less than 0.6 s after the one before are play and are not sent: a second Tap would send what was heard so far.
- No text (D5). Reduced motion gives a still face.

## Acceptance criteria
- [x] Every mood rule and limit is tested without a browser (`ui/tests/orb/mood.test.ts`, `face.test.ts`), and quick taps never reach Jarvis.
- [x] It reads at full size, in the corner beside a Panel, and with an ended timer (screenshots at 800 x 480).
- [x] On the Pi: CPU and memory against D11.
- [x] Darren has seen it on the real screen.

## Comments

- 2026-12-29, Darren asked whether every mood of the prototype is in. 19 of its 23 are. Missing: `sulk`, `peek`, `hungry` and `gulp`, which belong to dragging and the bin. Also missing: stroking the Orb, the dance, the ring chase, hiding, the sparks and ripples, the sleeping Zs, and what it says in words (D5 allows no text).
- 2026-12-29: Darren wants its lines as text ("sure"): short, beside or under the Orb, gone after a few seconds. This changes D5 (no text) for these lines only.
- 2026-12-29: measured on the Pi together with 21 (18 to 20% of one core, 522 MB), see there.

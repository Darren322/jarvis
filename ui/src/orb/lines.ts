/** What the Orb says in words. All of it is made up here; none of it comes from the model. */

/** The most characters of a line: it fits two rows under the face of the corner Orb, also in a wide font. */
export const MAX_LINE_LENGTH = 34;

export type LineKind = 'done' | 'binned' | 'unbinned' | 'stroked' | 'woken' | 'sneezed' | 'danced' | 'chased' | 'spun';

export const LINES: Readonly<Record<LineKind, readonly string[]>> = {
  done: ['Delicious. One less, sir.', 'Splendid work, sir. Ours, mostly.', 'I feel lighter already, sir.'],
  binned: ['Straight in the bin. Charming.', 'Fine. I rather liked that one.', 'I shall try to forget it, sir.'],
  unbinned: ['I knew you would miss it, sir.', 'Changed your mind? Very wise.'],
  stroked: ['Do carry on, sir.', 'Mm. I am not a cat. Carry on.', 'A little to the left, sir.'],
  woken: ['Awake, sir. Quite awake.', 'I was only resting my eyes.'],
  sneezed: ['Pardon me, sir. Dust.', 'Excuse me. Fan trouble.'],
  danced: ['You saw nothing, sir.', 'I have been practising, sir.'],
  chased: ['I nearly had it, sir.', 'It started it, sir.'],
  spun: ['Whoa. Which week is it, sir?', 'Round and round. Splendid.'],
};

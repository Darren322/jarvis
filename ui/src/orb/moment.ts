/**
 * What the work board can tell the Orb. The Orb decides what it shows of it.
 *
 * - `held`: a card is in a hand, over nothing the Orb cares about;
 * - `near`: it is over Done, where the Orb eats it;
 * - `let-go`: it is in no hand any more, wherever it went, also when the board is gone;
 * - `done`, `binned`: it was put on Done, or in the bin;
 * - `unbinned`: it came out of the bin again;
 * - `refused`: a change was taken back.
 */
export type Moment = 'held' | 'near' | 'let-go' | 'done' | 'binned' | 'unbinned' | 'refused';

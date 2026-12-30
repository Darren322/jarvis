import { useState } from 'react';

export interface PictureProps {
  /** Jarvis's own address of it, never one on the internet. */
  readonly address: string;
  /** Called when there is none after all: Jarvis could not get it. */
  readonly onMissing: () => void;
}

/**
 * A result's picture. It is invisible until it is whole, so one that is slow or
 * never comes leaves what lies under it as it was. The title beside it says
 * what it is, and it has no words of its own.
 */
export function Picture({ address, onMissing }: PictureProps) {
  const [isHere, setIsHere] = useState(false);
  return <img className={isHere ? 'search-picture search-picture-here' : 'search-picture'} src={address} alt="" onLoad={() => setIsHere(true)} onError={onMissing} />;
}

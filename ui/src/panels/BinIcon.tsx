/** The bin of the board, and of what can be deleted. */
export function BinIcon() {
  return (
    <svg className="bin-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path className="bin-lid" d="M4 6.5h16M9.5 6V3.5h5V6" />
      <path d="M6 9.5l1 11h10l1-11M10.2 12l.3 6M13.8 12l-.3 6" />
    </svg>
  );
}

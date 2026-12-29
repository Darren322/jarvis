/** Says how many more there are than Jarvis sent; nothing when that is all. */
export function MoreNotShown({ total, shown }: { readonly total: number; readonly shown: number }) {
  return total > shown ? <p className="board-more">{total - shown} more not shown</p> : null;
}

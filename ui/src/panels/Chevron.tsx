const PATHS = { left: 'M15 5l-7 7 7 7', right: 'M9 5l7 7-7 7', up: 'M5 15l7-7 7 7', down: 'M5 9l7 7 7-7' } as const;

/** A sign that something goes that way. The words beside it, or the button's name, say what. */
export function Chevron({ way }: { readonly way: keyof typeof PATHS }) {
  return (
    <svg className="chevron" viewBox="0 0 24 24" aria-hidden="true">
      <path d={PATHS[way]} />
    </svg>
  );
}

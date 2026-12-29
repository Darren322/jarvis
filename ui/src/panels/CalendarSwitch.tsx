/** Leads from the month to the ring of the week and back. It is busy until Jarvis has read the other one. */
export function CalendarSwitch({ to, isBusy, onPress }: {
  readonly to: 'Month' | 'Week';
  readonly isBusy: boolean;
  readonly onPress: () => void;
}) {
  return (
    <button type="button" className="calendar-switch" aria-busy={isBusy} onClick={onPress}>
      {to}
    </button>
  );
}

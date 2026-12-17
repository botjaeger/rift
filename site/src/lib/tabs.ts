// ARIA tabs with automatic activation over a server-rendered [role="tablist"]. Without JavaScript
// every panel shows, one under the other; a hidden .js-only tablist goes with it.
export function wireTabs(list: HTMLElement, start = 0): void {
  const tabs = [...list.querySelectorAll<HTMLElement>('[role="tab"]')];
  const panels = tabs.map((t) => document.getElementById(t.getAttribute('aria-controls')!)!);
  const upright = list.getAttribute('aria-orientation') === 'vertical';
  const select = (i: number, focus: boolean) => {
    tabs.forEach((t, j) => {
      t.setAttribute('aria-selected', String(i === j));
      t.tabIndex = i === j ? 0 : -1;
      panels[j].hidden = i !== j;
    });
    if (focus) tabs[i].focus();
  };
  tabs.forEach((t, i) => {
    t.addEventListener('click', () => select(i, false));
    t.addEventListener('keydown', (e) => {
      const n = tabs.length;
      const next = { [upright ? 'ArrowDown' : 'ArrowRight']: (i + 1) % n, [upright ? 'ArrowUp' : 'ArrowLeft']: (i - 1 + n) % n, Home: 0, End: n - 1 }[e.key];
      if (next === undefined) return;
      e.preventDefault();
      select(next, true);
    });
  });
  select(Math.max(0, start), false);
}

// What works on the drawn phone (components/RiftPhone.astro): tabs, views, the filter, the agent's
// question and the key panel.
export function wirePhone(frame: HTMLElement): void {
  const phone = frame.querySelector<HTMLElement>('.rp-phone')!;
  const all = <T extends HTMLElement>(selector: string, root: ParentNode = phone) => [...root.querySelectorAll<T>(selector)];
  const one = <T extends HTMLElement>(selector: string, root: ParentNode = phone) => root.querySelector<T>(selector);
  const said = one('[data-phone-said]')!;
  const keys = one('[data-keys]')!;
  const still = matchMedia('(prefers-reduced-motion: reduce)');

  phone.inert = false;
  frame.setAttribute('role', 'group');

  // The agent. Its state lives on the phone, or on the scene when each scene has its own.
  const scopeOf = (e: HTMLElement) => e.closest<HTMLElement>('[data-state]')!;
  const timers = new Map<HTMLElement, number[]>();
  const seconds = (scope: HTMLElement, n: number) => all('[data-secs]', scope).forEach((e) => (e.textContent = String(n)));
  const setState = (scope: HTMLElement, state: string) => {
    scope.dataset.state = state;
    for (const e of all('[data-in]', scope)) e.hidden = !e.dataset.in!.split(' ').includes(state);
    for (const term of all('[data-term]', scope)) settle(term);
    if (home) sortTabs();
  };
  const stop = (scope: HTMLElement) => {
    timers.get(scope)?.forEach(clearTimeout);
    timers.delete(scope);
  };
  const answer = (scope: HTMLElement, yes: boolean) => {
    stop(scope);
    setState(scope, yes ? 'busy' : 'no');
    said.textContent = yes ? 'Claude is running the tests' : 'Not applied';
    if (!yes) return;
    seconds(scope, 0);
    timers.set(scope, [
      window.setTimeout(() => setState(scope, 'tested'), 2600),
      window.setTimeout(() => {
        setState(scope, 'done');
        said.textContent = 'Claude is done: 38 tests passed';
      }, 4200),
    ]);
  };
  setInterval(() => {
    if (still.matches) return;
    for (const e of all('[data-secs]')) if (e.offsetParent && /busy|tested/.test(scopeOf(e).dataset.state!)) e.textContent = String(Number(e.textContent) + 1);
  }, 1000);

  /** To the last line; the keyboard can reach the output only when it scrolls. */
  function settle(term: HTMLElement) {
    if (!term.offsetParent) return;
    term.tabIndex = term.scrollHeight > term.clientHeight ? 0 : -1;
    term.scrollTop = term.scrollHeight;
  }

  // fn: the panel belongs to the pane on screen.
  const setPanel = (open: boolean) => {
    const pane = all('.rp-pane').find((p) => !p.hidden);
    const host = pane?.hasAttribute('data-panel') ? pane : phone;
    host.dataset.panel = open ? 'open' : 'shut';
    keys.hidden = !open;
    for (const fn of all('[data-fn]', pane ?? phone)) {
      fn.setAttribute('aria-expanded', String(open));
      fn.classList.toggle('is-held', open);
    }
    const term = pane && one('[data-term]', pane);
    if (term) settle(term);
  };
  const sets = all('.rp-keytabs button', keys);
  const grids = all('.rp-keygrid', keys);
  sets.forEach((tab, i) =>
    tab.addEventListener('click', () => {
      sets.forEach((t, j) => t.setAttribute('aria-pressed', String(i === j)));
      grids.forEach((g, j) => (g.hidden = i !== j));
    }),
  );

  // The list of tabs.
  const home = one('[data-home]');
  const lists = all('[data-list]');
  const filter = one('[data-filter]');
  let shown = 'all';
  const statusOf = (tab: HTMLElement) => all('[data-status]', tab).find((l) => !l.hidden)!.dataset.status!;
  const rank = (tab: HTMLElement) => ({ waiting: 0, failed: 1 })[statusOf(tab)] ?? 2;
  const order = ['project1', 'project2', 'api', 'project3'];
  function sortTabs() {
    for (const list of lists) {
      const tabs = all('[data-open]', list);
      const sorted = [...tabs].sort((a, b) => rank(a) - rank(b) || order.indexOf(a.dataset.open!) - order.indexOf(b.dataset.open!));
      if (sorted.some((t, i) => t !== tabs[i])) list.append(...sorted);
      for (const t of tabs) t.hidden = shown !== 'all' && statusOf(t) !== shown;
    }
    const tabs = all('[data-open]', lists[0]);
    const count = (value: string) => String(value === 'all' ? tabs.length : tabs.filter((t) => statusOf(t) === value).length);
    for (const option of all('[data-value]', filter!)) option.lastElementChild!.textContent = count(option.dataset.value!);
    one('[data-count]', filter!)!.textContent = count(shown);
    one('[data-none]')!.hidden = tabs.some((t) => !t.hidden);
  }

  if (home && filter) {
    const opener = one('.rp-filterbtn', filter)!;
    const menu = one('.rp-menu', filter)!;
    const options = all('[data-value]', menu);
    const setMenu = (open: boolean) => {
      menu.hidden = !open;
      opener.setAttribute('aria-expanded', String(open));
      if (open) options.find((o) => o.dataset.value === shown)!.focus({ preventScroll: true });
    };
    opener.addEventListener('click', () => setMenu(menu.hasAttribute('hidden')));
    menu.addEventListener('click', (e) => {
      const option = (e.target as HTMLElement).closest<HTMLElement>('[data-value]');
      if (!option) return;
      shown = option.dataset.value!;
      for (const o of options) o.setAttribute('aria-checked', String(o === option));
      one('[data-name]', filter)!.textContent = option.children[1].textContent;
      sortTabs();
      setMenu(false);
      opener.focus({ preventScroll: true });
    });
    filter.addEventListener('keydown', (e) => {
      if (menu.hidden) return;
      if (e.key === 'Escape' || e.key === 'Tab') {
        if (e.key === 'Escape') e.preventDefault();
        setMenu(false);
        opener.focus({ preventScroll: true });
        return;
      }
      const at = options.indexOf(document.activeElement as HTMLElement);
      const n = options.length;
      const to = { ArrowDown: (at + 1) % n, ArrowUp: (at - 1 + n) % n, Home: 0, End: n - 1 }[e.key];
      if (to === undefined) return;
      e.preventDefault();
      options[to].focus({ preventScroll: true });
    });
    document.addEventListener('pointerdown', (e) => {
      if (!menu.hidden && !filter.contains(e.target as Node)) setMenu(false);
    });

    const views = all('[data-view]');
    const setView = (view: string) => {
      for (const v of views) v.setAttribute('aria-pressed', String(v.dataset.view === view));
      for (const l of lists) l.hidden = l.dataset.list !== view;
    };
    for (const v of views) v.addEventListener('click', () => setView(v.dataset.view!));

    let from: HTMLElement | null = null;
    const open = (tab: HTMLElement) => {
      from = tab;
      for (const t of all('[data-open]')) {
        const on = t.dataset.open === tab.dataset.open;
        t.classList.toggle('is-current', on);
        if (on) t.setAttribute('aria-current', 'true');
        else t.removeAttribute('aria-current');
      }
      const pane = one(`[data-pane="${tab.dataset.open}"]`)!;
      home.hidden = true;
      pane.hidden = false;
      settle(one('[data-term]', pane)!);
      one('[data-back]', pane)!.focus({ preventScroll: true });
      said.textContent = `${tab.dataset.open} is open`;
    };
    const back = () => {
      setPanel(false);
      for (const pane of all('[data-pane]')) pane.hidden = true;
      home.hidden = false;
      sortTabs();
      (from?.hidden ? opener : from)?.focus({ preventScroll: true });
      said.textContent = 'The list of tabs';
    };
    for (const t of all('[data-open]')) t.addEventListener('click', () => open(t));
    for (const b of all('[data-back]')) b.addEventListener('click', back);
  } else {
    // The scenes: each starts over when the list beside the phone shows it.
    const list = document.querySelector<HTMLElement>('[data-pick="scene"]')!;
    let at = '';
    const start = () => {
      const scene = list.querySelector<HTMLElement>('[aria-selected="true"]')!.dataset.item!;
      if (scene === at) return;
      at = scene;
      const pane = one(`[data-scene="${scene}"]`)!;
      for (const p of all('[data-scene]')) {
        stop(p);
        p.hidden = p !== pane;
      }
      setState(pane, pane.dataset.start!);
      seconds(pane, 2);
      setPanel(scene === 'panel');
    };
    list.addEventListener('click', start);
    list.addEventListener('keydown', start);
    start();
  }

  for (const fn of all('[data-fn]')) fn.addEventListener('click', () => setPanel(keys.hasAttribute('hidden')));
  for (const row of all('[data-answer]'))
    row.addEventListener('click', () => {
      const scope = scopeOf(row);
      const term = one('[data-term]', row.closest<HTMLElement>('.rp-pane')!)!;
      answer(scope, row.dataset.answer === 'yes');
      // The question goes away with the button that had the keyboard.
      term.focus({ preventScroll: true });
    });
  for (const term of all('[data-term]')) settle(term);
}

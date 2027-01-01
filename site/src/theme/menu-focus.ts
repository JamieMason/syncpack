/**
 * A phone shows the menu over the whole page, so it holds focus as a dialog
 * would. The security policy runs no inline script, so the page's one script
 * starts this.
 */
export function holdFocusInMenu() {
  const menu = document.querySelector<HTMLElement>('#menu');
  if (!menu) return;
  const isOverlay = matchMedia('(width < 56rem)');

  menu.addEventListener('toggle', ({ newState }) => {
    const isOpen = newState === 'open';
    setOthersInert(menu, isOpen);
    if (isOpen) menu.querySelector<HTMLElement>('.menu-top .button')?.focus();
    else if (hasLostFocus(menu)) document.querySelector<HTMLElement>('.menu-button')?.focus();
  });

  // A wider window shows the menu in its own column, so the page beside it can't stay inert.
  isOverlay.addEventListener('change', ({ matches }) => {
    if (!matches && menu.matches(':popover-open')) menu.hidePopover();
  });
}

/** Take everything but the element out of reach of the keyboard and screen readers. */
function setOthersInert(element: HTMLElement, inert: boolean) {
  for (let node: Element = element; node.parentElement && node !== document.body; node = node.parentElement) {
    for (const sibling of node.parentElement.children) {
      if (sibling !== node && sibling instanceof HTMLElement) sibling.inert = inert;
    }
  }
}

/** Focus left with the menu, whether it went back to the page or stayed on a hidden link. */
function hasLostFocus(element: HTMLElement) {
  const focused = document.activeElement;
  return !focused || focused === document.body || element.contains(focused);
}

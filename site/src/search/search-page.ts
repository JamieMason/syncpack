import { countShown, describeResults } from './describe-results.ts';
import { loadEntries } from './load.ts';
import { type SearchEntry, search } from './search.ts';

const form = getElement('search-form', HTMLFormElement);
const results = getElement('search-results', HTMLOListElement);
const status = getElement('search-status', HTMLElement);
const more = getElement('search-more', HTMLButtonElement);
const index = getElement('all-pages', HTMLElement);

let isShowingAll = false;

restoreForm();
showResults();
form.addEventListener('input', () => {
  isShowingAll = false;
  showResults();
});
form.addEventListener('submit', event => {
  event.preventDefault();
  showResults();
});
more.addEventListener('click', showAll);

function getElement<T extends HTMLElement>(id: string, type: new () => T) {
  const element = document.getElementById(id);
  if (!(element instanceof type)) throw new Error(`The page has no #${id}`);
  return element;
}

/** A search has its own address, so it can be shared or reloaded. */
function restoreForm() {
  const parameters = new URLSearchParams(location.search);
  for (const control of form.elements) {
    if (control instanceof HTMLInputElement || control instanceof HTMLSelectElement)
      control.value = parameters.get(control.name) ?? '';
  }
}

function readForm() {
  const fields = [...new FormData(form)].flatMap(([name, value]) =>
    typeof value === 'string' && value.trim() ? [[name, value.trim()]] : [],
  );
  const parameters = new URLSearchParams(fields);
  const query = parameters.get('q') ?? '';
  const section = parameters.get('section') ?? undefined;
  return { query, section, address: parameters.toString() };
}

async function showResults() {
  const { query, section, address } = readForm();
  history.replaceState(null, '', address ? `?${address}` : location.pathname);
  const isSearching = Boolean(query) || Boolean(section);
  index.hidden = isSearching;
  if (!isSearching) {
    results.replaceChildren();
    status.textContent = '';
    more.hidden = true;
    return;
  }
  try {
    const { entries, missedWords } = search(await loadEntries(), {
      query,
      section,
    });
    // Typing continues while the index loads. Only show the latest search.
    if (readForm().address !== address) return;
    const count = entries.length;
    const shown = countShown(count, { hasQuery: Boolean(query), isShowingAll });
    results.replaceChildren(...entries.slice(0, shown).map(createResult));
    status.textContent = describeResults({ count, shown, missedWords, hasSection: Boolean(section) });
    more.hidden = shown === count;
    more.textContent = `Show all ${count} results`;
  } catch {
    index.hidden = false;
    more.hidden = true;
    results.replaceChildren();
    status.textContent = 'Search couldn’t load. Check your connection and try again, or find the name below.';
  }
}

/** The button hides once pressed, so move focus to the first new result. */
async function showAll() {
  const firstNew = results.children.length;
  isShowingAll = true;
  await showResults();
  results.children[firstNew]?.querySelector('a')?.focus();
}

function createResult({ title, path, summary }: SearchEntry) {
  const item = document.createElement('li');
  const link = document.createElement('a');
  link.href = path;
  link.textContent = title;
  const description = document.createElement('p');
  description.textContent = summary;
  item.append(link, description);
  return item;
}

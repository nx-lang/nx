// What every NX page shares: the element the app renders into.

/** The container the NX app renders into; the title names the column. */
export function mountChrome(title) {
  document.title = title;
  const main = document.getElementById("main");
  return main;
}

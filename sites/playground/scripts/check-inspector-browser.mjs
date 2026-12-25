// Real browser acceptance of Visual rows and inspectors against the actual NX source and edit pipeline.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createServer } from "node:net";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

const root = fileURLToPath(new URL("..", import.meta.url));
const socket = createServer();
await new Promise((resolve) => socket.listen(0, "127.0.0.1", resolve));
const port = socket.address().port;
await new Promise((resolve) => socket.close(resolve));
const server = spawn("pnpm", ["exec", "vite", "--host", "127.0.0.1", "--port", String(port), "--strictPort"], {
  cwd: root, detached: true, stdio: ["ignore", "pipe", "pipe"],
});
let log = "";
server.stdout.on("data", (data) => { log += data; });
server.stderr.on("data", (data) => { log += data; });
const base = `http://127.0.0.1:${port}/play/`;
let browser;
try {
  for (let attempt = 0; ; attempt++) {
    try { if ((await fetch(base)).ok) { break; } } catch {}
    if (attempt > 100) { throw new Error(log); }
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  browser = await chromium.launch({ executablePath: process.env.CHROME_PATH ?? "/usr/bin/chromium", headless: true });
  const page = await browser.newPage({ viewport: { width: 1500, height: 1000 } });
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(base + "gradients");
  const viewer = page.locator("nx-viewer");
  await viewer.locator(".row-element").first().waitFor({ timeout: 60_000 });
  const key = (name) => viewer.evaluate((element, name) => element.tree.nodes.find((node) => node.role === "element" && node.name === name)?.key, name);
  const row = (key) => viewer.locator(`[data-key="${key}"]`);
  const head = (key) => row(key).locator(":scope > .row-head");
  const inspector = (key) => row(key).locator(":scope > .inspector");
  const star = await key("Star"), circle = await key("Circle"), drawing = await key("Drawing");
  assert.ok(star && circle && drawing);

  // Selecting opens the inspector under the row; clicking the selected row closes and reopens it.
  await head(star).locator(".sheet-kind").click();
  assert.equal(await inspector(star).isVisible(), true);
  await head(star).locator(".sheet-kind").click();
  assert.equal(await inspector(star).count(), 0);
  assert.equal(await viewer.evaluate((element) => element.selection), star);
  await head(star).locator(".sheet-kind").click();
  assert.equal(await inspector(star).isVisible(), true);

  // A pin keeps Star open while Circle is selected; the row the reader acts on stays put.
  await head(star).getByRole("button", { name: "Pin Star", exact: true }).click();
  const before = await head(circle).boundingBox();
  await head(circle).locator(".sheet-kind").click();
  const after = await head(circle).boundingBox();
  assert.ok(Math.abs(before.y - after.y) < 3, `Circle's row moved ${after.y - before.y}px`);
  assert.equal(await inspector(star).isVisible(), true);
  assert.equal(await inspector(circle).isVisible(), true);

  // Scrubbing Star's outer radius goes live and commits once, as one undo step.
  const radius = row(`${star}.outerRadius`);
  const from = Number((await radius.locator(".sheet-value").textContent()).replace(/[^0-9.-]/g, ""));
  const lead = await radius.locator(":scope > .field-lead").boundingBox();
  await page.mouse.move(lead.x + lead.width / 2, lead.y + lead.height / 2);
  await page.mouse.down();
  for (let step = 1; step <= 10; step++) {
    await page.mouse.move(lead.x + lead.width / 2 + 4 + step * 3, lead.y + lead.height / 2);
  }
  await page.mouse.up();
  await page.waitForFunction((from) => {
    const value = Number(document.querySelector("nx-viewer").text.match(/outerRadius=(-?[0-9.]+)/)?.[1]);
    return value > from + 5 && value <= from + 10;
  }, from);
  await viewer.locator(".body").focus();
  await page.keyboard.press("Control+z");
  await page.waitForFunction((text) => document.querySelector("nx-viewer").text.includes(text), `outerRadius=${from}`);

  // An invalid entry keeps its inspector and field open, even across Source and back.
  const cx = row(`${star}.cx`);
  await cx.locator(".editable-value").first().click();
  await viewer.locator(".field").fill("invalid");
  await head(circle).locator(".sheet-kind").click();
  assert.equal(await inspector(star).isVisible(), true);
  assert.equal(await viewer.locator(".field").textContent(), "invalid");
  await viewer.locator(".field").press("Escape");

  // The host keeps pins across Source and Visual.
  await page.getByRole("button", { name: "Source", exact: true }).click();
  await page.getByRole("button", { name: "Visual", exact: true }).click();
  assert.equal(await head(star).locator(".row-pin").getAttribute("aria-pressed"), "true");

  // A row nothing holds folds its inspector with its children, and has no pin.
  assert.equal(await head(drawing).locator(".row-pin").count(), 0);
  await head(drawing).locator(".fold").click();
  assert.equal(await inspector(drawing).count(), 0);
  assert.equal(await row(circle).count(), 0);
  await head(drawing).locator(".fold").click();
  assert.equal(await inspector(drawing).isVisible(), true);

  // Keyboard: the selected row's mark of what it does not set, then its pin, are Tab stops, the pin
  // with a visible focus ring.
  await head(circle).locator(".sheet-kind").click();
  await page.keyboard.press("Tab");
  assert.equal(await head(circle).locator(".unset-mark").evaluate((button) => button.getRootNode().activeElement === button), true, "Tab reaches the mark");
  await page.keyboard.press("Tab");
  assert.equal(await head(circle).locator(".row-pin").evaluate((button) => button.getRootNode().activeElement === button), true, "Tab reaches the pin");
  await page.keyboard.press("Space");
  assert.equal(await head(circle).locator(".row-pin").getAttribute("aria-pressed"), "true");
  assert.equal(await head(circle).locator(".row-pin").evaluate((button) => getComputedStyle(button).outlineStyle), "solid");

  // An inspector shows what its element sets; the mark at the end of its header lists the rest, shown
  // under the pointer and in the selected row only.
  const mark = (key) => head(key).locator(".unset-mark");
  const popover = viewer.locator(".popover");
  const shown = () => inspector(circle).locator(":scope > .inspector-fields > .prop-field").count();
  const visible = (locator) => locator.evaluate((node) => getComputedStyle(node).visibility === "visible");
  const setCount = await shown();
  await page.mouse.move(0, 0);
  assert.match(await mark(circle).textContent(), /^\+[0-9]+$/);
  assert.equal(await visible(mark(circle)), true, "the selected row shows its mark");
  assert.equal(await visible(mark(star)), false, "another row does not");
  await head(star).hover();
  assert.equal(await visible(mark(star)), true, "until the pointer is over it");

  // Choosing a property opens its field in its place, which goes again when it is left empty; the
  // click that leaves it lands where it was aimed.
  await viewer.locator(".body").focus();
  await page.keyboard.press("Shift++");
  await popover.locator('.unset-row[data-name="stroke"]').waitFor();
  await page.keyboard.press("Escape");
  await mark(circle).click();
  await popover.locator('.unset-row[data-name="opacity"]').click();
  assert.equal(await shown(), setCount + 1);
  assert.equal(await viewer.locator(".field").textContent(), "1.0", "on its default");
  await head(star).locator(".sheet-kind").click();
  await page.waitForFunction((key) => document.querySelector("nx-viewer").selection === key, star);
  await page.waitForFunction(() => document.querySelector("nx-viewer").shadowRoot.querySelector(".dimmed-row") === null);
  await head(circle).locator(".sheet-kind").click();
  await mark(circle).click();
  await popover.locator('.unset-row[data-name="opacity"]').click();
  await viewer.locator(".field").fill("0.5");
  await viewer.locator(".field").press("Enter");
  await page.waitForFunction(() => document.querySelector("nx-viewer").text.includes("opacity=0.5"));
  await viewer.locator(".body").focus();
  await page.keyboard.press("Control+z");
  await page.waitForFunction(() => !document.querySelector("nx-viewer").text.includes("opacity=0.5"));

  // A new document drops the pins.
  await page.getByRole("combobox").first().selectOption("graphics");
  await page.waitForFunction(() => {
    const viewer = document.querySelector("nx-viewer");
    return viewer?.text.includes("RegularPolygon") && viewer.detailsState.pinned.length === 0;
  });
  await viewer.locator(".row-element").first().waitFor();
  // A root element's icon starts where the lets before it do.
  const [rootIcon, letStart] = await viewer.evaluate((element) => {
    const root = element.shadowRoot;
    const drawingRow = [...root.querySelectorAll(".row-element")].find((row) => row.querySelector(":scope > .row-head > .sheet-kind")?.textContent === "Drawing");
    const keyword = [...root.querySelectorAll(".t")].find((token) => token.textContent === "let");
    return [drawingRow.querySelector(":scope > .row-head > .element-icon").getBoundingClientRect().left, keyword.getBoundingClientRect().left];
  });
  assert.ok(Math.abs(rootIcon - letStart) < 0.5, `Drawing's icon starts ${rootIcon - letStart}px from let`);
  // However deep an item is and however long its line, its buttons end in one column inside the highlight.
  const ends = () => viewer.evaluate((element) => {
    const right = (node) => node.getBoundingClientRect().right;
    const menuOf = (title) => title.parentElement.querySelector(":scope > .item-menu.at-end > .row-menu");
    return {
      menus: [...element.shadowRoot.querySelectorAll(".item-menu.at-end > .row-menu")].map(right),
      // The last button of rows that are no list's items, and of element values, stand in that column too,
      // as do the menus of written rows and of items on one line.
      others: [...element.shadowRoot.querySelectorAll(".row-head > :is(.row-pin, .unset-mark):last-child, .row-anchor > .row-menu, .item-menu.row-end > .row-menu")].filter((mark) => mark.getClientRects().length > 0).map(right),
      // Fields' boxes end in one line, however deep the element value they are in.
      boxes: [...element.shadowRoot.querySelectorAll(".sheet-row.prop-field:not(.field-below, .nested-field.open) > .sheet-value")].filter((box) => box.getClientRects().length > 0).map(right),
      starts: Math.min(...[...element.shadowRoot.querySelectorAll(".row-anchor > .row-menu")].filter((mark) => mark.getClientRects().length > 0).map((mark) => mark.getBoundingClientRect().left)),
      // An open item's words, a line at a time, against where its menu starts.
      open: [...element.shadowRoot.querySelectorAll(".sheet:not(.folded, .row-element) > .sheet-head > .item-menu.at-end")].map((menu) =>
        Math.max(...[...menu.parentElement.children].filter((part) => part !== menu).flatMap((part) => [...part.getClientRects()].map((box) => box.right))) - menu.getBoundingClientRect().left),
      // Written rows' values, a line at a time, against where their menus start.
      values: [...element.shadowRoot.querySelectorAll(".sheet-row:not(.nested-field) > .sheet-value > .row-anchor > .row-menu")].flatMap((menu) => {
        const range = document.createRange();
        range.selectNodeContents(menu.closest(".sheet-value"));
        range.setEndBefore(menu.parentElement);
        return [...range.getClientRects()].map((box) => box.right - menu.getBoundingClientRect().left);
      }),
      cut: [...element.shadowRoot.querySelectorAll(".sheet.folded > .sheet-head:has(> .item-menu.at-end) > :is(.fold-title, .row-title)")].map((title) =>
        ({ over: right(title) - menuOf(title).getBoundingClientRect().left, row: title.matches(".row-title"), end: right(menuOf(title)), hidden: title.scrollWidth - title.clientWidth })),
      edge: right(element.shadowRoot.querySelector(".body")) - 8,
    };
  });
  const checkEnds = (found, from) => {
    assert.ok(found.menus.length > 0, `${from} draws items with menus`);
    for (const end of found.menus) {
      assert.ok(Math.abs(end - found.menus[0]) < 1.5 && end <= found.edge, `${from}: a menu ends at ${end}, not ${found.menus[0]} inside ${found.edge}`);
    }
    for (const end of found.others) {
      assert.ok(Math.abs(end - found.menus[0]) < 0.75, `${from}: a row's or a value's buttons end at ${end}, not ${found.menus[0]}`);
    }
    assert.ok(found.boxes.length === 0 || Number.isFinite(found.starts), `${from}: fields have menus`);
    for (const end of found.boxes) {
      assert.ok(Math.abs(end - found.boxes[0]) < 1.5 && end <= found.starts, `${from}: a field's box ends at ${end}, not ${found.boxes[0]} before the menus at ${found.starts}`);
    }
    assert.ok(found.open.every((over) => over < 0.5), `${from}: an open item's text wraps before its menu`);
    assert.ok(found.cut.every(({ over }) => over < 0.5), `${from}: an item's text ends before its menu`);
  };
  checkEnds(await ends(), "graphics");
  await page.getByRole("combobox").first().selectOption("visual-test-cases");
  await page.waitForFunction(() => document.querySelector("nx-viewer")?.text.includes("Fresh today"));
  await viewer.locator(".row-element").first().waitFor();
  checkEnds(await ends(), "visual-test-cases");
  // In a narrow pane the column follows the pane at once, an open item's text wraps before its menu,
  // and a folded one's is cut there.
  await page.getByRole("combobox").first().selectOption("settings-screen");
  await page.waitForFunction(() => document.querySelector("nx-viewer")?.text.includes("MemberRemoved"));
  await viewer.locator(".item-menu.at-end").first().waitFor({ state: "attached" });
  const wide = await ends();
  checkEnds(wide, "settings-screen");
  assert.ok(wide.values.length > 0 && wide.values.every((over) => over < 0.5), "values end before their menus");

  // Straight down the reading, the highlight and the menu go from row to row, never to what holds them,
  // and a click between two rows selects the one highlighted.
  const lines = await viewer.evaluate((element) => {
    const rows = [...element.shadowRoot.querySelectorAll('[data-key^="workspace.value."].prop-field')].slice(0, 5);
    const boxes = rows.map((row) => row.getBoundingClientRect());
    return { x: boxes[0].left + 60, top: boxes[0].top + 4, bottom: boxes[4].bottom - 4, first: boxes[0].bottom, second: boxes[1].top, keys: rows.map((row) => row.dataset.key), apart: boxes[1].top - boxes[0].bottom };
  });
  assert.ok(lines.apart > 0, "there is room between the fields");
  // What is highlighted, then the menus that show.
  const shownNow = () => viewer.evaluate((element) => {
    const menus = [...element.shadowRoot.querySelectorAll(".source .row-menu")].filter((menu) => getComputedStyle(menu).visibility === "visible" && menu.getClientRects().length > 0);
    return [element.shadowRoot.querySelector(".source .hovered")?.dataset.key, ...menus.map((menu) => menu.dataset.menuKey)].join();
  });
  const crossing = async (points) => {
    const crossed = [];
    for (const [x, y] of points) {
      await page.mouse.move(x, y);
      const shown = await shownNow();
      if (shown !== crossed.at(-1)) { crossed.push(shown); }
    }
    return crossed;
  };
  const steps = (from, to, by) => Array.from({ length: Math.floor((to - from) / by) }, (_, step) => from + step * by);
  const crossed = await crossing(steps(lines.top, lines.bottom, 0.5).map((y) => [lines.x, y]));
  assert.deepEqual(crossed, lines.keys.map((key) => `${key},${key}`), "each field is highlighted, with its menu, in turn");
  // The first half of the room is the field's above it, and the second the one's below.
  for (const [at, y] of [lines.first + lines.apart * 0.25, lines.second - lines.apart * 0.25].entries()) {
    await page.mouse.move(lines.x, y);
    assert.equal(await viewer.evaluate((element) => element.shadowRoot.querySelector(".source .hovered")?.dataset.key), lines.keys[at]);
    await page.mouse.click(lines.x, y);
    assert.equal(await viewer.evaluate((element) => element.selection), lines.keys[at], "a click between two fields selects the one highlighted");
  }

  // Down a list with room around the group in it, and inside the property that holds the list, whose
  // own menu stays out of sight.
  await page.mouse.move(0, 0);
  const members = await viewer.evaluate((element) => {
    element.selection = undefined;
    const of = (key) => [...element.shadowRoot.querySelectorAll("[data-key]")].find((node) => node.dataset.key === key);
    const item = (at) => of(`workspace.value.members.value[${at}]`).getBoundingClientRect();
    const menu = [...element.shadowRoot.querySelectorAll(".row-menu")].find((mark) => mark.dataset.menuKey === "workspace.value.members.value[3]").getBoundingClientRect();
    const field = of("workspace.value.members.value[1].email").getBoundingClientRect();
    return { x: item(0).left + 40, top: item(0).top + 4, bottom: item(3).top + 12, short: item(3), menu: menu.left + menu.width / 2, field };
  });
  const member = (at) => `workspace.value.members.value[${at}]`;
  assert.deepEqual(
    await crossing(steps(members.top, members.bottom, 0.5).map((y) => [members.x, y])),
    [member(0), member(1), ...["name", "email", "role", "lastSeen", "twoFactor"].map((name) => `${member(1)}.${name}`), member(2), member(3)].map((key) => `${key},${key}`),
    "each item, and each row of an open one, is highlighted in turn"
  );
  // Along a line, past its text, to its menu, near its top and its bottom, beside a longer line.
  for (const y of [members.short.top + 3, members.short.bottom - 3]) {
    assert.deepEqual(await crossing(steps(members.short.left + 20, members.menu, 4).map((x) => [x, y])), [`${member(3)},${member(3)}`], "the line stays highlighted up to its menu");
  }
  const along = (members.field.top + members.field.bottom) / 2;
  assert.deepEqual(
    await crossing(steps(members.field.left + 30, members.menu, 4).map((x) => [x, along])),
    [`${member(1)}.email,${member(1)}.email`],
    "and so does a row narrower than its highlight"
  );
  // From elsewhere, the empty room past a group is that of the property that holds it, not of the row there.
  const beside = (members.field.right + members.menu) / 2;
  await page.mouse.move(0, 0);
  await page.mouse.move(beside, along);
  assert.equal((await shownNow()).split(",")[0], "workspace.value.members");
  await page.mouse.click(beside, along);
  assert.equal(await viewer.evaluate((element) => element.selection), "workspace.value.members");
  await page.mouse.move(0, 0);
  const frames = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  // A field that widens its group as it is typed in keeps the group's menus in the column.
  const groupWidth = () => row("workspace.value.members.value[1]").evaluate((group) => group.offsetWidth);
  const narrower = await groupWidth();
  await row("workspace.value.members.value[1].email.value").click();
  await page.keyboard.type("a.much.longer.address.than.before.");
  await frames();
  assert.ok(await groupWidth() > narrower + 50, "the group widens");
  checkEnds(await ends(), "settings-screen, typing");
  await page.keyboard.press("Escape");
  await frames();
  assert.equal(await groupWidth(), narrower, "and narrows again");
  checkEnds(await ends(), "settings-screen, typed");
  await viewer.evaluate((element) => { element.style.width = "360px"; });
  await frames();
  checkEnds(await ends(), "settings-screen, just narrowed");
  await viewer.evaluate((element) => { element.folded = []; });
  await frames();
  const unfolded = await ends();
  checkEnds(unfolded, "settings-screen, all open");
  assert.ok(unfolded.open.length > 0, "items stand open");
  await viewer.evaluate((element) => {
    element.folded = [...element.shadowRoot.querySelectorAll(".item-menu.at-end > .row-menu")].map((menu) => menu.dataset.menuKey);
  });
  await frames();
  checkEnds(await ends(), "settings-screen, all folded");
  // A folded row's title too long for its line, as none here is, is cut before the row's buttons.
  await viewer.evaluate((element) => {
    element.shadowRoot.querySelector(".row-element.folded > .row-head:has(> .item-menu.at-end) > .row-title").textContent = "A long title ".repeat(8);
  });
  const lengthened = await ends();
  checkEnds(lengthened, "settings-screen, a long title");
  assert.ok(lengthened.cut.some(({ hidden, row }) => row && hidden > 0), "a folded row's title is cut");
  await viewer.evaluate((element) => { element.style.width = "260px"; });
  await frames();
  const { cut, edge } = await ends();
  const items = cut.filter(({ row }) => !row);
  assert.ok(items.some(({ hidden }) => hidden > 0), "a folded item's title is cut");
  assert.ok(items.every(({ end }) => end <= edge), "and its menu stays inside the highlight");
  await viewer.evaluate((element) => { element.style.width = ""; });

  const openAll = () => viewer.evaluate((element) => {
    element.folded = [];
    element.detailsState = { pinned: element.tree.nodes.filter((node) => node.role === "element").map((node) => node.key) };
  });
  // Fields' boxes end at one place in an element inside another, and in an element value inside an element value.
  await page.getByRole("combobox").first().selectOption("gradients");
  await page.waitForFunction(() => document.querySelector("nx-viewer")?.text.includes("Star"));
  await viewer.locator(".row-element").first().waitFor();
  await openAll();
  await frames();
  const deep = await viewer.evaluate((element) => ({
    rows: element.shadowRoot.querySelectorAll(".row-element .row-element > .inspector .prop-field").length,
    values: element.shadowRoot.querySelectorAll(".nested-field.open .nested-field.open .prop-field").length,
  }));
  assert.ok(deep.rows > 0 && deep.values > 0, `fields stand open at every depth: ${JSON.stringify(deep)}`);
  const everyDepth = await ends();
  assert.ok(everyDepth.boxes.length > deep.rows / 2);
  checkEnds({ ...everyDepth, menus: everyDepth.menus.length > 0 ? everyDepth.menus : everyDepth.others }, "gradients, all open");
  // A folded element value's named-values button stands inside its box.
  await page.getByRole("combobox").first().selectOption("visual-test-cases");
  await page.waitForFunction(() => document.querySelector("nx-viewer")?.text.includes("let painted"));
  await viewer.locator(".row-element").first().waitFor();
  await viewer.evaluate((element) => {
    element.folded = ["painted.value.paint.value"];
    element.detailsState = { pinned: ["painted.value"] };
  });
  await viewer.locator(".nested-field:not(.open) .named-values").first().waitFor({ state: "attached" });
  const past = await viewer.evaluate((element) => [...element.shadowRoot.querySelectorAll(".nested-field:not(.open) > .sheet-value > .row-anchor > .named-values")]
    .map((button) => button.getBoundingClientRect().right - button.closest(".sheet-value").getBoundingClientRect().right));
  assert.ok(past.length > 0 && past.every((over) => over <= 0), `a value's named-values button stands inside its box: ${past}`);

  // Rows, and the if lines among them, keep a steady rhythm: each starts one source line below the last.
  await page.getByRole("combobox").first().selectOption("orders-dashboard");
  await page.waitForFunction(() => document.querySelector("nx-viewer")?.text.includes("CustomerLine"));
  await viewer.locator(".row-element").first().waitFor();
  const tops = await viewer.evaluate((element) => {
    const declaration = [...element.shadowRoot.querySelectorAll(".fold-declaration")].find((node) => node.textContent.startsWith("let <CustomerLine"));
    const top = (node) => node.getBoundingClientRect().top;
    const rows = [...declaration.querySelectorAll(".row-head")].map(top);
    const lines = [...declaration.querySelectorAll(".block-line > .t")].filter((node) => /^(if|})$/.test(node.textContent.trim())).map(top);
    const line = parseFloat(getComputedStyle(declaration).lineHeight);
    return { line, all: [...rows, ...lines].sort((a, b) => a - b) };
  });
  assert.equal(tops.all.length, 6, "Row, two Texts, if, Badge and the closing brace");
  // The Row's own inspector is between it and the first Text.
  for (let index = 2; index < tops.all.length; index++) {
    assert.ok(Math.abs(tops.all[index] - tops.all[index - 1] - tops.line) < 0.5, `line ${index} is ${tops.all[index] - tops.all[index - 1]}px below the last`);
  }
  // And their boxes end where those around them do.
  await openAll();
  await frames();
  assert.ok(await viewer.evaluate((element) => element.shadowRoot.querySelectorAll(".row-element .as-written .row-element > .inspector .prop-field").length) > 0, "fields stand open inside an if");
  const written = await ends();
  checkEnds({ ...written, menus: written.menus.length > 0 ? written.menus : written.others }, "orders-dashboard, all open");

  // Another example opens as its own document: its viewer never shows the last one's tree, and takes
  // none of its selection or folds.
  await viewer.evaluate((last) => {
    last.expandAll();
    last.selection = last.tree.nodes[0].key;
    window.shown = [];
    const watch = () => {
      const viewer = document.querySelector("nx-viewer");
      if (viewer !== null && viewer !== last && viewer.tree !== undefined) { window.shown.push(viewer.text.includes("CustomerLine")); }
      window.watching = requestAnimationFrame(watch);
    };
    watch();
  });
  await page.getByRole("combobox").first().selectOption("graphics");
  await page.waitForFunction(() => document.querySelector("nx-viewer")?.text.includes("RegularPolygon"));
  await viewer.locator(".row-element").first().waitFor();
  const opened = await viewer.evaluate((element) => {
    cancelAnimationFrame(window.watching);
    return { shown: window.shown, selection: element.selection, runs: element.folded.filter((key) => key.startsWith("run:")).length };
  });
  assert.ok(!opened.shown.includes(true), "the last example's tree is not shown in the new viewer");
  assert.equal(opened.selection, undefined);
  assert.equal(opened.runs, 1, "the supporting declarations start folded");

  if (process.env.NX_INSPECTOR_SCREENSHOT) {
    await page.screenshot({ path: process.env.NX_INSPECTOR_SCREENSHOT, fullPage: true });
  }
  assert.deepEqual(errors, []);
  console.log("PASS: rows, inspectors, close and reopen, pins, anchoring, scrubbing with one undo step, invalid entries, view restoration, folds, keyboard focus, listing and adding unset properties, row rhythm and switching examples.");
} finally {
  await browser?.close();
  try { process.kill(-server.pid, "SIGTERM"); } catch {}
}

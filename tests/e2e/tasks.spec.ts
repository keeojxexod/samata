import { test, expect, open } from './fixtures';

test('tasks view opens from sidebar as read-only table without content filter', async ({ page }) => {
  await open(page);
  const tasksNav = page.locator('button.nav-main[data-view="tasks"]');
  await expect(tasksNav).toBeVisible();
  await tasksNav.click();

  const dbv = page.locator('.dbv[data-db="system-tasks"]');
  await expect(dbv).toBeVisible({ timeout: 10000 });
  await expect(dbv.locator('.title')).toHaveText(/Tasks|Задачи/, { timeout: 10000 });

  // Read-only: no + New row button, no + Add property header button, no Automations button
  await expect(dbv.locator('.new-group')).toHaveCount(0);
  await expect(dbv.locator('.add-row')).toHaveCount(0);
  await expect(dbv.locator('.th.add')).toHaveCount(0);

  // Filter panel excludes Page content / Backlinks to current filters
  await dbv.locator('button[data-tip*="Filter"], button[data-tip*="Фильтр"]').click();
  const filterPop = page.locator('.db-pop.popover:not([inert])');
  await expect(filterPop).toBeVisible();
  await filterPop.locator('button.add').click();
  const propOptions = await filterPop.locator('.rule select').first().locator('option').allTextContents();
  expect(propOptions.join(' ')).not.toMatch(/Page content|Содержимое страницы|Backlinks to current|Обратные ссылки на текущую/);
  await page.keyboard.press('Escape');
});

test('/task is removed; task list item syncs text and status to Tasks table and opens parent page', async ({ page }) => {
  await open(page);
  await page.click('.sidebar >> text=Study plan');

  const editor = page.locator('.prose').first();
  await expect(editor).toBeVisible({ timeout: 10000 });
  await page.locator('.tail').click();
  await page.keyboard.press('Enter');

  // Verify /task command no longer exists
  await page.keyboard.type('/task');
  await page.waitForTimeout(300);
  await expect(page.locator('.suggest .row').filter({ hasText: /^Task$|^Задача$/ })).toHaveCount(0);
  for (let i = 0; i < 5; i++) await page.keyboard.press('Backspace');

  // Create a task list item via [] shortcut
  await page.keyboard.type('[] ');
  const taskItem = editor.locator('li[data-type="taskItem"]').last();
  await expect(taskItem).toBeVisible({ timeout: 5000 });

  // Add an empty item too via Enter — neither empty item should enter Tasks table
  await page.keyboard.type('Read paper');
  await page.keyboard.press('Enter');
  await expect(editor.locator('li[data-type="taskItem"]')).toHaveCount(5); // 3 seeded + 2 new

  // Click status picker on our new task item and choose In progress / В работе
  const readPaperItem = editor.locator('li[data-type="taskItem"]').filter({ hasText: 'Read paper' });
  await readPaperItem.locator('.task-item-check').click();
  const statusPopover = page.locator('.db-pop.popover:not([inert])');
  await expect(statusPopover).toBeVisible();
  await statusPopover.locator('.opt:has-text("In progress"), .opt:has-text("В работе")').click();
  await expect(readPaperItem).toHaveAttribute('data-status', 'in_progress');
  await expect(readPaperItem).toHaveAttribute('data-checked', 'false');

  // Open Tasks view from sidebar: "Read paper" is listed with status In progress and parent Study plan
  await page.locator('button.nav-main[data-view="tasks"]').click();
  const dbv = page.locator('.dbv[data-db="system-tasks"]');
  await expect(dbv).toBeVisible({ timeout: 10000 });

  const row = dbv.locator('.tr').filter({ hasText: 'Read paper' });
  await expect(row).toHaveCount(1, { timeout: 10000 });
  await expect(row).toContainText(/In progress|В работе/);
  await expect(row).toContainText('Study plan');

  // Edit title directly in Tasks table -> syncs back to parent page
  await row.locator('.td').first().dblclick();
  const titleInput = page.locator('textarea.cell-edit');
  await expect(titleInput).toBeVisible({ timeout: 5000 });
  await titleInput.fill('Read updated paper');
  await titleInput.press('Enter');

  const updatedRow = dbv.locator('.tr').filter({ hasText: 'Read updated paper' });
  await expect(updatedRow).toHaveCount(1, { timeout: 5000 });

  // Edit status directly in Tasks table -> syncs back to parent page
  await updatedRow.locator('.td').nth(1).click();
  const picker = page.locator('.db-pop.popover:not([inert])');
  await expect(picker).toBeVisible({ timeout: 5000 });
  await picker.locator('.opt:has-text("Done"), .opt:has-text("Готово")').click();
  await expect(updatedRow).toContainText(/Done|Готово/);

  // Double-clicking read-only Created cell (index 3) opens parent page where changes persist
  await updatedRow.locator('.td').nth(3).dblclick();
  await expect(page.locator('h1.title')).toHaveText('Study plan', { timeout: 10000 });

  const reloadedItem = page.locator('.prose li[data-type="taskItem"]').filter({ hasText: 'Read updated paper' });
  await expect(reloadedItem).toHaveCount(1, { timeout: 5000 });
  await expect(reloadedItem).toHaveAttribute('data-status', 'done');
  await expect(reloadedItem).toHaveAttribute('data-checked', 'true');

  // Ctrl+Click toggles back to todo quickly
  await reloadedItem.locator('.task-item-check').click({ modifiers: ['Control'] });
  await expect(reloadedItem).toHaveAttribute('data-status', 'todo');
  await expect(reloadedItem).toHaveAttribute('data-checked', 'false');
});

test('Tasks database can be embedded onto any page with custom views and filters', async ({ page }) => {
  await open(page);
  await page.click('.sidebar >> text=Study plan');

  const editor = page.locator('.prose').first();
  await expect(editor).toBeVisible({ timeout: 10000 });
  await page.locator('.tail').click();
  await page.keyboard.press('Enter');

  // Add a task directly on Study plan
  await page.keyboard.type('[] Ship inline tasks');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter'); // exit taskList
  await page.waitForTimeout(500);

  // Embed linked database -> Tasks / Задачи
  await page.keyboard.type('/linked');
  await page.waitForTimeout(300);
  await page.keyboard.press('Enter');
  const dbMenu = page.locator('[role="menu"]');
  await expect(dbMenu).toBeVisible({ timeout: 5000 });
  await dbMenu.getByRole('menuitem', { name: /^Tasks$|^Задачи$/ }).click();

  const embedded = editor.locator('.database-block .dbv[data-db="system-tasks"]');
  await expect(embedded).toBeVisible({ timeout: 10000 });
  await expect(embedded.locator('.tr').filter({ hasText: 'Ship inline tasks' })).toHaveCount(1, { timeout: 10000 });
  // Read-only embedded block has no + New
  await expect(embedded.locator('.new-group')).toHaveCount(0);

  // Embedded block supports updating inline task right inside the live open page
  const embeddedRow = embedded.locator('.tr').filter({ hasText: 'Ship inline tasks' });
  await embeddedRow.locator('.td').nth(1).click();
  const embeddedPicker = page.locator('.db-pop.popover:not([inert])');
  await expect(embeddedPicker).toBeVisible({ timeout: 5000 });
  await embeddedPicker.locator('.opt:has-text("In progress"), .opt:has-text("В работе")').click();
  await expect(editor.locator('li[data-type="taskItem"]').filter({ hasText: 'Ship inline tasks' })).toHaveAttribute('data-status', 'in_progress');

  // Embedded block supports adding custom views (e.g. Board) independently
  await embedded.locator('.add-view').click();
  const viewMenu = page.locator('[role="menu"]');
  await viewMenu.getByRole('menuitem', { name: /Board|Доска/ }).click();
  await expect(embedded.locator('.board')).toBeVisible({ timeout: 5000 });
  await expect(embedded.locator('.card').filter({ hasText: 'Ship inline tasks' })).toHaveCount(1);
});

test('Ctrl+Enter toggles task item and cycles todo -> in_progress -> done; icons align and match size; Tasks shows created & edited', async ({ page }) => {
  await open(page);
  await page.click('.sidebar >> text=Study plan');

  const editor = page.locator('.prose').first();
  await expect(editor).toBeVisible({ timeout: 10000 });
  await page.locator('.tail').click();
  await page.keyboard.press('Enter');

  // Type plain text then convert to task item with Ctrl+Enter; cursor stays on the same line
  await page.keyboard.type('Quick hotkey');
  await page.keyboard.press('Control+Enter');
  const item = editor.locator('li[data-type="taskItem"]').filter({ hasText: 'Quick hotkey' });
  await expect(item).toHaveCount(1, { timeout: 5000 });
  await expect(item).toHaveAttribute('data-status', 'todo');

  // Typing immediately after Ctrl+Enter proves cursor stayed in the same line
  await page.keyboard.type(' task');
  await expect(item).toContainText('Quick hotkey task');

  // Repeated Ctrl+Enter cycles todo -> in_progress -> done -> todo
  await page.keyboard.press('Control+Enter');
  await expect(item).toHaveAttribute('data-status', 'in_progress');

  // Measure SVG diameter and vertical center alignment between todo and in_progress
  const metrics = await editor.evaluate((root) => {
    const rows = [...root.querySelectorAll('li[data-type="taskItem"]')];
    const stats = rows.map((li) => {
      const btn = li.querySelector('.task-item-check') as HTMLElement | null;
      const svg = li.querySelector('.task-item-check svg') as SVGElement | null;
      const p = li.querySelector(':scope > div > p') as HTMLElement | null;
      const btnBox = btn?.getBoundingClientRect();
      const svgBox = svg?.getBoundingClientRect();
      const range = document.createRange();
      let lineCenterY: number | null = null;
      if (p) {
        range.selectNodeContents(p);
        const firstRect = range.getClientRects()[0] ?? p.getBoundingClientRect();
        lineCenterY = firstRect.top + firstRect.height / 2;
      }
      return {
        status: li.getAttribute('data-status'),
        svgW: svgBox ? Math.round(svgBox.width) : null,
        svgH: svgBox ? Math.round(svgBox.height) : null,
        checkCenterY: btnBox ? btnBox.top + btnBox.height / 2 : null,
        lineCenterY,
      };
    });
    return stats;
  });
  expect(metrics.length).toBeGreaterThanOrEqual(2);
  for (const m of metrics) {
    expect(m.svgW).toBe(18);
    expect(m.svgH).toBe(18);
    if (m.checkCenterY !== null && m.lineCenterY !== null) {
      expect(Math.abs(m.checkCenterY - m.lineCenterY)).toBeLessThanOrEqual(2);
    }
  }

  await page.keyboard.press('Control+Enter');
  await expect(item).toHaveAttribute('data-status', 'done');
  await expect(item).toHaveAttribute('data-checked', 'true');

  await page.keyboard.press('Control+Enter');
  await expect(item).toHaveAttribute('data-status', 'todo');
  await expect(item).toHaveAttribute('data-checked', 'false');

  // Open Tasks database and verify Created & Edited columns exist and populate
  await page.locator('button.nav-main[data-view="tasks"]').click();
  const dbv = page.locator('.dbv[data-db="system-tasks"]');
  await expect(dbv).toBeVisible({ timeout: 10000 });
  const headers = await dbv.locator('.th').allTextContents();
  expect(headers.join(' | ')).toMatch(/Created|Время создания/);
  expect(headers.join(' | ')).toMatch(/Edited|Last edited|Время изменения/);

  const row = dbv.locator('.tr').filter({ hasText: 'Quick hotkey task' });
  await expect(row).toHaveCount(1, { timeout: 10000 });
  // Created and Edited cells should be populated (not blank); ignore trailing .td.filler
  const cells = await row.locator('.td:not(.filler)').allTextContents();
  expect(cells.length).toBe(5);
  expect(cells.slice(3).every((c) => c.trim().length > 0)).toBe(true);
});

test('Tab and Shift-Tab indent and outdent task items consistently across 1, 2, 3 and align page chips', async ({ page }) => {
  await open(page);
  await page.click('.sidebar >> text=Study plan');

  const editor = page.locator('.prose').first();
  await expect(editor).toBeVisible({ timeout: 10000 });
  await page.locator('.tail').click();
  await page.keyboard.press('Enter');
  await page.keyboard.type('Divider');
  await page.keyboard.press('Enter');

  // Create three sibling tasks: 1, 2, 3 (plus a chip on task 2)
  await page.keyboard.type('[] Task one');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Task two @Welcome');
  await page.waitForTimeout(300);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(200);
  await page.keyboard.press('Enter');
  await page.keyboard.type('Task three');
  await page.waitForTimeout(200);

  const t1 = editor.locator('li[data-type="taskItem"]').filter({ hasText: 'Task one' });
  const t2 = editor.locator('li[data-type="taskItem"]').filter({ hasText: 'Task two' });
  const t3 = editor.locator('li[data-type="taskItem"]').filter({ hasText: 'Task three' });
  await expect(t1).toHaveCount(1, { timeout: 5000 });
  await expect(t2).toHaveCount(1, { timeout: 5000 });
  await expect(t3).toHaveCount(1, { timeout: 5000 });

  const checkLeft = (loc: typeof t1) => loc.locator(':scope > label .task-item-check').evaluate((el) => el.getBoundingClientRect().left);
  const x0 = await checkLeft(t1);

  // 1x Tab on Task 1 -> +28px; Shift-Tab -> 0px; extra Shift-Tab stays top-level task
  await t1.locator(':scope > div > p').click();
  await page.keyboard.press('Tab');
  await expect(t1).toHaveAttribute('data-indent', '1');
  await expect(t1.locator(':scope > div > p')).not.toHaveAttribute('data-indent', '1');
  await expect.poll(async () => Math.round((await checkLeft(t1)) - x0)).toBe(28);
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Shift+Tab');
  await expect(t1).toHaveCount(1);
  await expect.poll(async () => Math.round((await checkLeft(t1)) - x0)).toBe(0);

  // 2x Tab on Task 2 -> +56px (Task 1 & Task 3 stay at x0)
  await t2.locator(':scope > div > p').click();
  await page.keyboard.press('Tab');
  await expect.poll(async () => Math.round((await checkLeft(t2)) - x0)).toBe(28);
  await page.keyboard.press('Tab');
  await expect(t2).toHaveAttribute('data-indent', '2');
  await expect.poll(async () => Math.round((await checkLeft(t2)) - x0)).toBe(56);
  expect(Math.round((await checkLeft(t1)) - x0)).toBe(0);
  expect(Math.round((await checkLeft(t3)) - x0)).toBe(0);

  // 2x Tab on Task 3 -> MUST ALSO be +56px (exact match with Task 2!), Task 1 stays at 0, Task 2 stays at 56
  await t3.locator(':scope > div > p').click();
  await page.keyboard.press('Tab');
  await expect.poll(async () => Math.round((await checkLeft(t3)) - x0)).toBe(28);
  await page.keyboard.press('Tab');
  await expect(t3).toHaveAttribute('data-indent', '2');
  await expect.poll(async () => Math.round((await checkLeft(t3)) - x0)).toBe(56);
  expect(Math.round((await checkLeft(t1)) - x0)).toBe(0);
  expect(Math.round((await checkLeft(t2)) - x0)).toBe(56);

  // 3rd Tab on Task 3 -> +84px, then Shift-Tab steps cleanly 84 -> 56 -> 28 -> 0
  await page.keyboard.press('Tab');
  await expect.poll(async () => Math.round((await checkLeft(t3)) - x0)).toBe(84);
  await page.keyboard.press('Shift+Tab');
  await expect.poll(async () => Math.round((await checkLeft(t3)) - x0)).toBe(56);
  await page.keyboard.press('Shift+Tab');
  await expect.poll(async () => Math.round((await checkLeft(t3)) - x0)).toBe(28);
  await page.keyboard.press('Shift+Tab');
  await expect.poll(async () => Math.round((await checkLeft(t3)) - x0)).toBe(0);

  // Enter at end of indented Task 2 creates a task at indent 2; Enter on that empty item steps back to indent 1
  await t2.locator(':scope > div > p').click();
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  const allItems = editor.locator('li[data-type="taskItem"]');
  const t2Child = allItems.nth((await allItems.count()) - 2);
  await expect(t2Child).toHaveAttribute('data-indent', '2');
  await page.keyboard.press('Enter');
  await expect(t2Child).toHaveAttribute('data-indent', '1');

  // Verify chip icon and title vertical centers inside .chip
  const chip = editor.locator('.chip.page').first();
  if (await chip.count()) {
    const chipMetrics = await chip.evaluate((el) => {
      const icon = el.querySelector('.chip-icon')?.getBoundingClientRect();
      const title = el.querySelector('.chip-title')?.getBoundingClientRect();
      return {
        iconMid: icon ? icon.top + icon.height / 2 : null,
        titleMid: title ? title.top + title.height / 2 : null,
      };
    });
    if (chipMetrics.iconMid !== null && chipMetrics.titleMid !== null) {
      expect(Math.abs(chipMetrics.iconMid - chipMetrics.titleMid)).toBeLessThanOrEqual(2);
    }
  }
});

test('pressing Delete at end of a Ctrl+Enter task above an empty line does not create a second task', async ({ page }) => {
  await open(page);
  await page.click('.sidebar >> text=Getting started');
  const editor = page.locator('.prose').first();
  await expect(editor).toBeVisible();
  await page.locator('.tail').click();
  await page.keyboard.press('Enter');
  await page.keyboard.type('Single task line');
  await page.keyboard.press('Enter'); // trailing empty paragraph right below
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('End');

  const beforeCount = await editor.locator('li[data-type="taskItem"]').count();
  await page.keyboard.press('Control+Enter');
  await expect(editor.locator('li[data-type="taskItem"]')).toHaveCount(beforeCount + 1);

  await page.keyboard.press('Delete');
  await expect(editor.locator('li[data-type="taskItem"]')).toHaveCount(beforeCount + 1);
  await expect(editor.locator('li[data-type="taskItem"]', { hasText: 'Single task line' })).toHaveCount(1);
});

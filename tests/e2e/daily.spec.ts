import { test, expect, open } from './fixtures';

const isoOffset = (days: number) => {
  const d = new Date();
  d.setDate(d.getDate() + days);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
};
const todayStr = () => isoOffset(0);

test('daily notes, human titles, reminders, sidebar calendar navigation & slashes work', async ({ page }) => {
  const today = todayStr();
  const tomorrow = isoOffset(1);
  await open(page);

  await test.step('first launch opens Today daily draft with human title without creating DB row', async () => {
    await expect(page.locator('h1.title.daily-title')).toHaveText(/Today|Сегодня/);
    await expect(page.locator('.daily-sub')).toContainText(today);
    await expect(page.locator('.mini-cal')).toBeVisible();
    const calBox = await page.locator('.mini-cal').boundingBox();
    const navBox = await page.locator('.sidebar .views').boundingBox();
    expect(calBox).toBeTruthy();
    expect(navBox).toBeTruthy();
    expect(calBox!.y).toBeLessThan(navBox!.y);

    const todayBtn = page.locator(`.mini-cal .cal-day[data-date="${today}"]`);
    await expect(todayBtn).toBeVisible();
    await expect(todayBtn).not.toHaveClass(/has-note/);
    await expect(page.locator('.sidebar [role="tree"] .row', { hasText: /Today|Сегодня/ })).toHaveCount(0);
  });

  await test.step('typing in draft materializes daily page smoothly and displays human title in sidebar', async () => {
    const editor = page.locator('.prose').first();
    await editor.click();
    await page.keyboard.type('First thought for today');

    const todayBtn = page.locator(`.mini-cal .cal-day[data-date="${today}"]`);
    await expect(todayBtn).toHaveClass(/has-note/, { timeout: 5000 });
    await page.waitForTimeout(500);
    await expect(editor).toContainText('First thought for today');
    await expect(page.locator('.sidebar [role="tree"] .row', { hasText: /Today|Сегодня/ }).first()).toBeVisible();
  });

  await test.step('sidebar Today item sits above calendar, calendar collapses on hover, and Today returns', async () => {
    const todayLink = page.locator('.sidebar .top-today [data-view="today"]');
    await expect(todayLink).toBeVisible();
    const todayBox = await todayLink.boundingBox();
    const calBox = await page.locator('.mini-cal').boundingBox();
    expect(todayBox && calBox).toBeTruthy();
    expect(todayBox!.y).toBeLessThan(calBox!.y);
    await expect(page.locator('.mini-cal .today-btn')).toHaveCount(0);

    const modeBtn = page.locator('.mini-cal .mode-btn');
    await expect(modeBtn).toHaveCSS('opacity', '0');
    await page.locator('.mini-cal').hover();
    await expect(modeBtn).toHaveCSS('opacity', '1');
    await modeBtn.click();
    await expect(page.locator('.mini-cal .cal-day')).toHaveCount(7);
    await modeBtn.click();
    await expect(page.locator('.mini-cal .cal-day')).toHaveCount(42);

    const monthBefore = await page.locator('.mini-cal .cal-month').textContent();
    await page.locator('.mini-cal .prev-btn').click();
    await expect(page.locator('.mini-cal .cal-month')).not.toHaveText(monthBefore ?? '');
    await expect(page.locator('.mini-cal .cal-day')).toHaveCount(42);

    const otherDay = page.locator('.mini-cal .cal-day:not(.outside)').first();
    const otherIso = (await otherDay.getAttribute('data-date'))!;
    await otherDay.click();
    await expect(page.locator('.daily-sub')).toContainText(otherIso);

    await todayLink.click();
    await expect(page.locator('h1.title.daily-title')).toHaveText(/Today|Сегодня/);
    await expect(page.locator('.mini-cal .cal-month')).toHaveText(monthBefore ?? '');
  });

  await test.step('middle-clicking Tomorrow opens a tab labeled Tomorrow', async () => {
    const tomorrowBtn = page.locator(`.mini-cal .cal-day[data-date="${tomorrow}"]`);
    if (await tomorrowBtn.count()) {
      await tomorrowBtn.click({ button: 'middle' });
      await expect(page.locator('.titlebar [role=tab]', { hasText: /Tomorrow|Завтра/ })).toBeVisible({ timeout: 5000 });
    }
  });

  await test.step('daily context lists activity and All entries shows human daily name & Daily note kind', async () => {
    await expect(page.locator('.daily-context')).toBeVisible();
    await expect(page.locator('.daily-context')).toContainText(/Getting started|Study plan/);

    await page.locator('button.nav-main[data-view="entries"]').click();
    const dbv = page.locator('.dbv[data-db="all-pages"]');
    await expect(dbv).toBeVisible();
    const dailyRow = dbv.locator('.tr', { hasText: /Today|Сегодня/ }).first();
    await expect(dailyRow).toBeVisible();
    await expect(dailyRow).toContainText(/Daily note|Ежедневная запись/);
  });

  await test.step('Ctrl+K puts Today first when empty, Enter opens it, and search finds daily notes', async () => {
    await page.keyboard.press('Control+k');
    const searchInput = page.locator('.modal .search input');
    await expect(searchInput).toBeVisible();
    const firstHit = page.locator('.modal .results button.hit').first();
    await expect(firstHit).toContainText(/Today|Сегодня/);
    await searchInput.fill(today);
    await expect(page.locator('.modal .results button.hit', { hasText: /Today|Сегодня/ }).first()).toBeVisible();
    await searchInput.fill('Today');
    await expect(page.locator('.modal .results button.hit', { hasText: /Today|Сегодня/ }).first()).toBeVisible();
    await searchInput.fill('');
    await expect(firstHit).toContainText(/Today|Сегодня/);
    await page.keyboard.press('Enter');
    await expect(page.locator('h1.title.daily-title')).toHaveText(/Today|Сегодня/);
  });

  await test.step('/date, /insert-date, and /add-reminder work, format compactly, dim past, edit on click, and roll up to day pages', async () => {
    await page.click('.sidebar >> text=Getting started');
    const editor = page.locator('.prose').first();
    await editor.click();
    await page.keyboard.press('End');
    await page.keyboard.press('Enter');

    await page.keyboard.type('/');
    await expect(page.locator('.suggest')).toBeVisible();
    await page.locator('.suggest .row', { hasText: /Today’s Date|Текущая дата/ }).click();
    await expect(editor.locator('.chip.page', { hasText: /Today|Сегодня/ })).toBeVisible({ timeout: 5000 });
    // The chip goes in as-is, with no space after it (and the caret right after it).
    expect(await page.evaluate(() => (window as any).__editor.state.selection.$from.nodeBefore?.type.name ?? null)).toBe('mention');

    await page.keyboard.type('/');
    await expect(page.locator('.suggest')).toBeVisible();
    await page.locator('.suggest .row', { hasText: /Insert Date|Вставить дату/ }).click();
    const pop = page.locator('.db-pop.popover');
    await expect(pop).toBeVisible();
    await expect(pop.locator('button.pop-item', { hasText: /Clear|Очистить/ })).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(pop).toHaveCount(0);

    await page.keyboard.type('/');
    await expect(page.locator('.suggest')).toBeVisible();
    await page.locator('.suggest .row', { hasText: /Insert Date|Вставить дату/ }).click();
    await expect(pop).toBeVisible();
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('Enter');
    await expect(editor.locator('.chip.page', { hasText: /Tomorrow|Завтра/ })).toBeVisible({ timeout: 5000 });

    // Create a task with two reminders: one past today (dimmed) and one tomorrow ("Tomorrow, 11:45")
    await page.keyboard.press('Enter');
    await page.keyboard.type('Prepare sprint review ');
    await page.keyboard.press('Control+Enter');
    await page.keyboard.type('/');
    await expect(page.locator('.suggest')).toBeVisible();
    await page.locator('.suggest .row', { hasText: /Add Reminder|Добавить напоминание/ }).click();
    await expect(pop).toBeVisible();
    await pop.locator('input[type="time"]').fill('00:01');
    await pop.locator('button.primary').click();

    const pastChip = editor.locator('.reminder-chip[data-reminder-at$="T00:01"]');
    await expect(pastChip).toHaveText('00:01');
    await expect(pastChip).toHaveClass(/past/);
    // Likewise, the reminder chip is not followed by a space.
    expect(await page.evaluate(() => (window as any).__editor.state.selection.$from.nodeBefore?.type.name ?? null)).toBe('reminder');

    // Add second reminder on the same task for tomorrow at 11:45
    await page.keyboard.type('/');
    await expect(page.locator('.suggest')).toBeVisible();
    await page.locator('.suggest .row', { hasText: /Add Reminder|Добавить напоминание/ }).click();
    await expect(pop).toBeVisible();
    await pop.locator('button.chip', { hasText: /Tomorrow|Завтра/ }).click();
    await pop.locator('input[type="time"]').fill('11:45');
    await pop.locator('button.primary').click();

    const tmrChip = editor.locator(`.reminder-chip[data-reminder-at="${tomorrow}T11:45"]`);
    await expect(tmrChip).toHaveText(/Tomorrow, 11:45|Завтра, 11:45/);
    await expect(tmrChip).not.toHaveClass(/past/);

    // Clicking the chip re-opens Date+Time picker and updates time to 14:20
    await tmrChip.click();
    await expect(pop).toBeVisible();
    await pop.locator('input[type="time"]').fill('14:20');
    await pop.locator('button.primary').click();
    await expect(editor.locator(`.reminder-chip[data-reminder-at="${tomorrow}T14:20"]`)).toHaveText(/Tomorrow, 14:20|Завтра, 14:20/);

    await page.waitForTimeout(450);

    // Check Today shows today's 00:01 block
    await page.locator(`.mini-cal .cal-day[data-date="${today}"]`).click();
    await expect(page.locator('.daily-reminders')).toContainText('Prepare sprint review');
    await expect(page.locator('.daily-reminders')).toContainText('00:01');

    // Check Tomorrow shows tomorrow's 14:20 block
    const tmrNav = page.locator(`.mini-cal .cal-day[data-date="${tomorrow}"]`);
    if (await tmrNav.count()) {
      await tmrNav.click();
      await expect(page.locator('.daily-reminders')).toContainText('Prepare sprint review');
      await expect(page.locator('.daily-reminders')).toContainText('14:20');
    }
  });

  await test.step('reloading after saving session restores previous view instead of forcing Today', async () => {
    await page.click('.sidebar >> text=Study plan');
    await expect(page.locator('h1.title')).toHaveText('Study plan');
    await page.waitForTimeout(450);
    await page.reload();
    await page.locator('.sidebar').waitFor();
    await expect(page.locator('h1.title')).toHaveText('Study plan');
  });

  await test.step('scrolling while text is selected in a long page preserves selection', async () => {
    const editor = page.locator('.prose').first();
    await editor.click();
    for (let i = 0; i < 30; i++) {
      await page.keyboard.press('Enter');
      await page.keyboard.type(`Line ${i} long page selection test`);
    }
    const scroller = page.locator('.scroller').first();
    await scroller.evaluate((el) => {
      el.scrollTop = 0;
    });
    const firstPara = editor.locator('p', { hasText: 'Line 0' }).first();
    const box = (await firstPara.boundingBox())!;
    await page.mouse.move(box.x + 10, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + 150, box.y + box.height / 2);
    await scroller.evaluate((el) => {
      el.scrollTop = 200;
    });
    await page.waitForTimeout(100);
    await page.mouse.up();
    const selLen = await page.evaluate(() => (window.getSelection()?.toString() ?? '').length);
    expect(selLen).toBeGreaterThan(0);
  });
});

test('repeating reminders, completed task reminders, missed past reminders on Today, and single reopen summary toast', async ({
  page,
}) => {
  const yesterday = isoOffset(-1);
  const today = todayStr();
  const tomorrow = isoOffset(1);
  const afterTomorrow = isoOffset(2);
  await open(page);

  await page.click('.sidebar >> text=Getting started');
  const editor = page.locator('.prose').first();
  await expect(editor).toBeVisible();
  await page.locator('.tail').click();
  await page.keyboard.press('Enter');

  // 1. Add a completed task with a daily repeating reminder until tomorrow at 23:55
  await page.keyboard.type('[] Daily sync standup ');
  const taskItem = editor.locator('li[data-type="taskItem"]', { hasText: 'Daily sync standup' }).last();
  await expect(taskItem).toBeVisible();
  await page.keyboard.type('/');
  await expect(page.locator('.suggest')).toBeVisible();
  await page.locator('.suggest .row', { hasText: /Add Reminder|Добавить напоминание/ }).click();

  const pop = page.locator('.db-pop.popover');
  await expect(pop).toBeVisible();
  await expect(pop.locator('input[type="date"]')).toHaveCount(0);
  await pop.locator('input[type="time"]').fill('23:55');
  await pop.locator('select').selectOption('daily');
  await expect(pop.locator('input[type="date"]')).toHaveCount(0);
  await pop.locator('button.primary').click();

  const repChip = taskItem.locator('.reminder-chip[data-reminder-repeat="daily"]');
  await expect(repChip).toBeVisible();
  await expect(repChip.locator('.rep')).toBeVisible();
  await expect(repChip).not.toHaveClass(/past/);

  // Mark task Done — completed tasks must keep their reminder active/visible
  await taskItem.locator('.task-item-check').click({ modifiers: ['Control'] });
  await expect(taskItem).toHaveAttribute('data-status', 'done');

  // 2. Also add a missed one-off reminder dated yesterday at 09:15 (back in real past -> missed while closed on reload)
  await page.locator('.tail').click();
  await page.keyboard.press('Enter');
  await page.keyboard.type('Overdue tax payment ');
  await page.keyboard.type('/');
  await expect(page.locator('.suggest')).toBeVisible();
  await page.locator('.suggest .row', { hasText: /Add Reminder|Добавить напоминание/ }).click();
  await expect(pop).toBeVisible();
  await pop.locator('input[type="time"]').fill('09:15');
  await pop.locator('button.primary').click();

  // Edit the chip input date? Easier: use Yesterday button or navigate previous day in mini-picker
  const overdueChip = editor.locator('p', { hasText: 'Overdue tax payment' }).locator('.reminder-chip');
  await overdueChip.click();
  await expect(pop).toBeVisible();
  const yestDayBtn = pop.locator(`button.day[aria-label="${yesterday}"]`);
  if (await yestDayBtn.count()) {
    await yestDayBtn.click();
  } else {
    await pop.locator('.cal-head button.icon-btn').first().click();
    await pop.locator(`button.day[aria-label="${yesterday}"]`).click();
  }
  await pop.locator('button.primary').click();
  await expect(overdueChip).toHaveAttribute('data-reminder-at', `${yesterday}T09:15`);
  await expect(overdueChip).toHaveClass(/past/);

  await page.waitForTimeout(550);

  // 3. Open Today -> shows both Today's daily reminder (for completed task) AND Yesterday's missed reminder
  await page.locator(`.mini-cal .cal-day[data-date="${today}"]`).click();
  const dailyReminders = page.locator('.daily-reminders');
  await expect(dailyReminders).toBeVisible({ timeout: 5000 });
  await expect(dailyReminders).toContainText('Daily sync standup');
  await expect(dailyReminders).toContainText('23:55');
  await expect(dailyReminders).toContainText('Overdue tax payment');
  await expect(dailyReminders).toContainText(/Yesterday, 09:15|Вчера, 09:15/);

  // 4. Tomorrow and day after Tomorrow show repeating Daily sync standup;
  // adding a reminder while ON Today updates .daily-reminders immediately without leaving the page!
  const openCalDate = async (iso: string) => {
    const btn = page.locator(`.mini-cal .cal-day[data-date="${iso}"]`);
    if (!(await btn.count())) await page.locator('.mini-cal .next-btn').click();
    await page.locator(`.mini-cal .cal-day[data-date="${iso}"]`).click();
  };
  await openCalDate(tomorrow);
  await expect(page.locator('.daily-reminders')).toContainText('Daily sync standup');

  await openCalDate(afterTomorrow);
  await expect(page.locator('.daily-reminders')).toContainText('Daily sync standup');

  // Return to Today and insert a new reminder directly on Today -> updates .daily-reminders in place
  await page.locator(`.mini-cal .cal-day[data-date="${today}"]`).click();
  const todayEditor = page.locator('.prose').first();
  await todayEditor.click();
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Live today reminder ');
  await page.keyboard.type('/');
  await expect(page.locator('.suggest')).toBeVisible();
  await page.locator('.suggest .row', { hasText: /Add Reminder|Добавить напоминание/ }).click();
  await expect(pop).toBeVisible();
  await pop.locator('input[type="time"]').fill('23:50');
  await pop.locator('button.primary').click();
  await expect(page.locator('.daily-reminders')).toContainText('Live today reminder', { timeout: 5000 });

  // Page chip & reminder chip text sit on the same baseline as surrounding paragraph text;
  // #Tasks shows its icon in the chip; reminder Remove icon sits on bottom-left away from Save.
  await page.keyboard.type(' ');
  await page.keyboard.type('/');
  await expect(page.locator('.suggest')).toBeVisible();
  await page.locator('.suggest .row', { hasText: /Today’s Date|Текущая дата/ }).click();

  await page.keyboard.type(' #Tasks');
  await expect(page.locator('.suggest')).toBeVisible();
  const tasksOption = page.locator('.suggest .row', { hasText: /^Tasks$|^Задачи$/ }).first();
  if (await tasksOption.count()) {
    await tasksOption.click();
    const tasksIconSvg = todayEditor.locator('.chip.page', { hasText: /Tasks|Задачи/ }).last().locator('.chip-icon svg');
    await expect(tasksIconSvg).toBeVisible();
  }

  const baselines = await todayEditor.evaluate((root) => {
    const p = Array.from(root.querySelectorAll('p')).find((el) => el.textContent?.includes('Live today reminder'));
    if (!p) return null;
    const textBottom = (el: Element | Text | null | undefined) => {
      if (!el) return null;
      const r = document.createRange();
      r.selectNodeContents(el);
      return r.getBoundingClientRect().bottom;
    };
    const plainNode = Array.from(p.childNodes).find((n) => n.nodeType === 3 && (n.textContent ?? '').includes('Live today'));
    const remText = p.querySelector('.reminder-chip .text');
    const pageText = p.querySelector('.chip.page .chip-title');
    return {
      plain: textBottom(plainNode),
      rem: textBottom(remText),
      page: textBottom(pageText),
    };
  });
  expect(baselines && baselines.plain && baselines.rem && baselines.page).toBeTruthy();
  expect(Math.abs(baselines!.plain! - baselines!.rem!)).toBeLessThanOrEqual(1);
  expect(Math.abs(baselines!.plain! - baselines!.page!)).toBeLessThanOrEqual(1);

  const weights = await todayEditor.evaluate((root) => {
    const p = root.querySelector('p');
    const chip = root.querySelector('.chip.page');
    return {
      body: p ? getComputedStyle(p).fontWeight : null,
      chip: chip ? getComputedStyle(chip).fontWeight : null,
    };
  });
  expect(weights.chip).toBe(weights.body);

  // Slash menu wrap-around ArrowUp / ArrowDown reveals full top/bottom items without fade clipping
  await todayEditor.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' /');
  const scroller = page.locator('.suggest .suggest-scroll');
  await expect(scroller).toBeVisible();
  await page.keyboard.press('ArrowUp');
  const lastMetric = await scroller.evaluate((el) => {
    const sel = el.querySelector('.row.selected') as HTMLElement | null;
    const sr = el.getBoundingClientRect();
    const rr = sel?.getBoundingClientRect();
    return {
      hasFadeBottom: el.classList.contains('fade-bottom'),
      fitsBottom: rr ? rr.bottom <= sr.bottom + 1 : false,
    };
  });
  expect(lastMetric.hasFadeBottom).toBe(false);
  expect(lastMetric.fitsBottom).toBe(true);

  await page.keyboard.press('ArrowDown');
  const firstMetric = await scroller.evaluate((el) => {
    const sel = el.querySelector('.row.selected') as HTMLElement | null;
    const sr = el.getBoundingClientRect();
    const rr = sel?.getBoundingClientRect();
    return {
      scrollTop: el.scrollTop,
      hasFadeTop: el.classList.contains('fade-top'),
      fitsTop: rr ? rr.top >= sr.top - 1 : false,
    };
  });
  expect(firstMetric.scrollTop).toBe(0);
  expect(firstMetric.hasFadeTop).toBe(false);
  expect(firstMetric.fitsTop).toBe(true);
  await page.keyboard.press('Escape');
  await page.keyboard.press('Backspace');

  // Today sidebar item shows upcoming reminders counter for today (23:50 reminder above is upcoming)
  const todayCounter = page.locator('.sidebar .top-today .count');
  await expect(todayCounter).toBeVisible({ timeout: 5000 });
  const countNum = Number((await todayCounter.textContent())?.trim() || '0');
  expect(countNum).toBeGreaterThanOrEqual(1);

  // Ctrl+Shift+Space from another view opens Today directly without Quick Capture modal
  await page.locator('button.nav-main[data-view="home"]').click();
  await expect(page.locator('h1.view-title')).toBeVisible();
  await page.keyboard.press('Control+Shift+Space');
  await expect(page.locator('h1.title.daily-title')).toHaveText(/Today|Сегодня/);
  await expect(page.locator('.modal', { hasText: /Quick Capture|Быстрая запись/i })).toHaveCount(0);

  // Reminder dialog puts trash icon button on bottom-left, far from Save on right
  const liveChip = todayEditor.locator('.reminder-chip[data-reminder-at$="T23:50"]').last();
  await liveChip.click();
  await expect(pop).toBeVisible();
  const rmBox = await pop.locator('button.dp-remove').boundingBox();
  const saveBox = await pop.locator('button.primary').boundingBox();
  expect(rmBox && saveBox).toBeTruthy();
  expect(rmBox!.x + rmBox!.width).toBeLessThan(saveBox!.x);
  await page.keyboard.press('Escape');

  // 5. Reopening the app fires ONLY ONE summary notification toast for missed reminder(s) and persists fired state
  await page.evaluate(() => localStorage.removeItem('samata.devmock.firedReminders.v1'));
  await page.reload();
  await page.locator('.sidebar').waitFor();
  const missedToast = page.locator('.toast', { hasText: /missed|пропущен/i });
  await expect(missedToast).toHaveCount(1, { timeout: 6000 });

  // Second reload must NOT emit the missed toast again
  await page.reload();
  await page.locator('.sidebar').waitFor();
  await page.waitForTimeout(700);
  await expect(page.locator('.toast', { hasText: /missed|пропущен/i })).toHaveCount(0);
});

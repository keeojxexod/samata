import { test, expect, open } from './fixtures';

test('tasks view opens from sidebar and shows database', async ({ page }) => {
  await open(page);
  // Sidebar should have Tasks nav button under Calendar
  const tasksNav = page.locator('button.nav-main[data-view="tasks"]');
  await expect(tasksNav).toBeVisible();

  // Click Tasks in the sidebar
  await tasksNav.click();

  // The Tasks database view should be shown
  await expect(page.locator('.dbv')).toBeVisible({ timeout: 10000 });
  await expect(page.locator('.dbv .title')).toHaveText(/Tasks|Задачи/, { timeout: 10000 });
});

test('typing /task inserts an interactive task block into page editor', async ({ page }) => {
  await open(page);

  // Open an editable page from the sidebar
  await page.click('.sidebar >> text=Study plan');

  // Wait for the page content / editor to appear
  const editor = page.locator('.prose, .tiptap');
  await expect(editor.first()).toBeVisible({ timeout: 10000 });
  await editor.first().click();
  await page.keyboard.press('Control+End');
  await page.keyboard.press('Enter');

  // Type /task
  await page.keyboard.type('/task');
  await page.waitForTimeout(400);
  await page.keyboard.press('Enter');

  // Verify task strip is inserted
  const taskStrip = page.locator('.task-strip').first();
  await expect(taskStrip).toBeVisible({ timeout: 10000 });

  // Verify elements inside task strip: checkbox and content slot are visible by default
  await expect(taskStrip.locator('.task-check')).toBeVisible();
  const slot = taskStrip.locator('.task-content-slot');
  const input = taskStrip.locator('.task-content-dom');
  await expect(input).toBeVisible();

  // Hover reveals empty property chips and open button
  await taskStrip.hover();
  await expect(taskStrip.locator('.open-btn')).toBeVisible();

  // Type task title quickly
  await input.click();
  await page.keyboard.type('Buy coffee', { delay: 20 });
  await expect(input).toHaveText('Buy coffee');

  // Click checkbox to toggle completed state
  await taskStrip.locator('.task-check').click();
  await expect(taskStrip.locator('.task-check.checked')).toBeVisible();
  await expect(slot).toHaveClass(/done/);

  // Toggle back
  await taskStrip.locator('.task-check').click();
  await expect(taskStrip.locator('.task-check.checked')).toHaveCount(0);

  // Hover reveals add property button and open button
  await taskStrip.hover();
  await expect(taskStrip.locator('.open-btn')).toBeVisible();
  const addBtn = taskStrip.locator('.add-btn');
  await expect(addBtn).toBeVisible();

  // Click add button to open menu and choose Priority
  await addBtn.click();
  const addMenu = page.locator('.add-prop-menu');
  await expect(addMenu).toBeVisible();
  await addMenu.locator('button:has-text("Priority"), button:has-text("Приоритет")').click();

  // Option picker popover for priority should open (the active non-inert popover)
  const popover = page.locator('.db-pop.popover:not([inert])');
  await expect(popover).toBeVisible();
  // Close popovers
  await page.keyboard.press('Escape');
  await page.waitForTimeout(100);
  await page.keyboard.press('Escape');
  await expect(page.locator('.db-pop.popover')).toHaveCount(0);

  // Press Enter on task item to create a new task
  await input.click();
  await page.keyboard.press('Enter');
  await page.waitForTimeout(300);

  // There should now be 2 task strips
  await expect(page.locator('.task-strip')).toHaveCount(2);

  // The newly created task strip should be focused and empty
  const secondInput = page.locator('.task-strip').nth(1).locator('.task-content-dom');
  await expect(secondInput).toHaveText('');

  // Pressing Enter on empty task dismisses it (exit list mode)
  await page.keyboard.press('Enter');
  await page.waitForTimeout(300);
  await expect(page.locator('.task-strip')).toHaveCount(1);
});

test('mentioning a task page via @ inserts a taskBlock', async ({ page }) => {
  await open(page);

  // Open an editable page
  await page.click('.sidebar >> text=Study plan');
  const editor = page.locator('.prose');
  await expect(editor.first()).toBeVisible({ timeout: 10000 });
  await editor.first().locator('p').last().click();
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');

  // Type /task to create a task with a known title
  await page.keyboard.type('/task');
  await page.waitForTimeout(400);
  await page.keyboard.press('Enter');
  const taskStrip = page.locator('.task-strip').first();
  await expect(taskStrip).toBeVisible({ timeout: 10000 });
  await taskStrip.locator('.task-content-dom').click();
  await page.keyboard.type('SpecialTaskForMention');
  await page.waitForTimeout(400);

  // Now create a new paragraph at the end of the page and mention this task
  await page.locator('.tail').click();
  await page.keyboard.press('Enter');
  await page.waitForTimeout(200);
  await page.keyboard.type('@SpecialTask');
  await page.waitForTimeout(500);

  // Expect mention suggestion list to show the task
  const suggestion = page.locator('.suggest .row').filter({ hasText: 'SpecialTaskForMention' });
  await expect(suggestion.first()).toBeVisible({ timeout: 10000 });
  await page.keyboard.press('Enter');
  await page.waitForTimeout(400);

  // Since it was solo on a line, it is inserted as a taskBlock
  const allTasks = page.locator('.task-strip');
  await expect(allTasks).toHaveCount(2);

  // Now inside a normal text paragraph, mention the task inline
  const para = editor.first().locator('p').first();
  await para.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' and remember ');
  await page.keyboard.type('@SpecialTask');
  await page.waitForTimeout(500);
  const inlineSuggestion = page.locator('.suggest .row').filter({ hasText: 'SpecialTaskForMention' });
  await expect(inlineSuggestion.first()).toBeVisible({ timeout: 10000 });
  await page.keyboard.press('Enter');
  await page.waitForTimeout(400);

  // It should be inserted inline as .chip.task
  const inlineChip = page.locator('.chip.task');
  await expect(inlineChip.first()).toBeVisible();

  // Clicking check on inline task toggles done status and styles
  const checkBtn = inlineChip.first().locator('.chip-task-check');
  await expect(checkBtn).toBeVisible();
  await checkBtn.click();
  await expect(checkBtn).toHaveClass(/checked/);
  await expect(inlineChip.first()).toHaveClass(/done/);
  await expect(inlineChip.first().locator('.chip-title')).toHaveClass(/done/);
});

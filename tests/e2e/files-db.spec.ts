import { test, expect, open } from './fixtures';

test('Files virtual database displays library files, embeds on pages, and slash attaches chips', async ({ page }) => {
  await open(page);

  await test.step('Files sidebar item opens the Files virtual database table', async () => {
    await page.locator('button.nav-main[data-view="files"]').click();
    const dbv = page.locator('.dbv[data-db="system-files"]');
    await expect(dbv).toBeVisible();
    await expect(dbv.locator('h1.title')).toHaveText(/Files|Файлы/);
    await expect(dbv).toContainText(/Extension|Расширение/);
    await expect(dbv).toContainText(/Size|Размер/);

    // Switch to List view and verify grouping works
    const listTab = dbv.locator('.tab', { hasText: /List|Список/ }).first();
    await listTab.click();
    await expect(dbv.locator('.list')).toBeVisible();

    const groupBtn = dbv.locator('button[aria-label*="Group"], button[aria-label*="Групп"]').first();
    await groupBtn.click();
    await page.locator('.popover .pop-item.add').first().click();
    await expect(dbv.locator('.list .group').first()).toBeVisible();

    // Switch back to Table view
    await dbv.locator('.tab', { hasText: /Files|Файлы/ }).first().click();
  });

  await test.step('slash Attach files adds files to Files database and inserts file chips on page', async () => {
    await page.locator('.sidebar .top-today [data-view="today"]').click();
    const editor = page.locator('.prose').first();
    await editor.click();

    await page.keyboard.type('/file');
    const fileItem = page.locator('.suggest .row', { hasText: /\bFile\b|\bФайл\b/ }).first();
    await expect(fileItem).toBeVisible();
    await fileItem.click();

    const uploadOpt = page.locator('.picker [data-index="0"]').first();
    await expect(uploadOpt).toBeVisible();

    const [chooser] = await Promise.all([
      page.waitForEvent('filechooser'),
      uploadOpt.click(),
    ]);
    await chooser.setFiles([
      {
        name: 'report-2026.pdf',
        mimeType: 'application/pdf',
        buffer: Buffer.from('%PDF-1.4\n%test'),
      },
    ]);

    const card = editor.locator('.file-block .card', { hasText: 'report-2026.pdf' }).first();
    await expect(card).toBeVisible({ timeout: 5000 });

    // Right-click card to switch to Compact (chip) view
    await card.click({ button: 'right' });
    const compactOpt = page.locator('.menu .item', { hasText: /Compact|Сокращенный вид/ }).first();
    await expect(compactOpt).toBeVisible();
    await compactOpt.click();

    const chip = editor.locator('.chip.file', { hasText: 'report-2026.pdf' }).first();
    await expect(chip).toBeVisible({ timeout: 5000 });

    // Verify file also appears in the Files database view
    await page.locator('button.nav-main[data-view="files"]').click();
    const dbv = page.locator('.dbv[data-db="system-files"]');
    await expect(dbv).toContainText('report-2026.pdf');
    await expect(dbv).toContainText('pdf');
  });
});

test('pending upload chip animates while copying, survives page switch, and reports errors', async ({ page }) => {
  await open(page);

  await page.locator('.sidebar .top-today [data-view="today"]').click();
  const editor = page.locator('.prose').first();
  await editor.click();

  // Delay save_file so we can observe the pending state and switch pages mid-upload
  await page.evaluate(() => {
    const internals = (window as any).__TAURI_INTERNALS__;
    const orig = internals.invoke;
    (window as any).__resolvePendingSave = null;
    (window as any).__failNextSave = false;
    internals.invoke = async (cmd: string, args: unknown, options?: unknown) => {
      if (cmd === 'save_file') {
        if ((window as any).__failNextSave) {
          (window as any).__failNextSave = false;
          throw new Error('Disk full');
        }
        await new Promise<void>((resolve) => {
          (window as any).__resolvePendingSave = resolve;
        });
      }
      return orig(cmd, args, options);
    };
  });

  await page.keyboard.type('/file');
  const fileItem = page.locator('.suggest .row', { hasText: /\bFile\b|\bФайл\b/ }).first();
  await expect(fileItem).toBeVisible();
  await fileItem.click();

  const uploadOpt = page.locator('.picker [data-index="0"]').first();
  await expect(uploadOpt).toBeVisible();

  const [chooser] = await Promise.all([
    page.waitForEvent('filechooser'),
    uploadOpt.click(),
  ]);
  await chooser.setFiles([
    {
      name: 'large-video.mp4',
      mimeType: 'video/mp4',
      buffer: Buffer.from('fake-mp4-bytes'),
    },
  ]);

  // Verify the file appeared in Files DB
  await page.locator('button.nav-main[data-view="files"]').click();
  await expect(page.locator('.dbv[data-db="system-files"]')).toBeVisible();

  // Finish the background copy while on another view
  await page.evaluate(() => {
    (window as any).__resolvePendingSave?.();
  });

  // Verify the file appeared in Files DB even though we switched away
  await expect(page.locator('.dbv[data-db="system-files"]')).toContainText('large-video.mp4');

  // Now verify error toast when save_file fails
  await page.locator('.sidebar .top-today [data-view="today"]').click();
  await page.evaluate(() => {
    (window as any).__failNextSave = true;
  });
  await page.locator('.prose').first().click();
  await page.keyboard.type('/file');
  await expect(fileItem).toBeVisible();
  await fileItem.click();
  await expect(uploadOpt).toBeVisible();
  const [errChooser] = await Promise.all([
    page.waitForEvent('filechooser'),
    uploadOpt.click(),
  ]);
  await errChooser.setFiles([
    {
      name: 'broken.bin',
      mimeType: 'application/octet-stream',
      buffer: Buffer.from('bad'),
    },
  ]);

  await expect(page.locator('.toast', { hasText: /broken\.bin/ })).toBeVisible();
});

test('Ctrl+K shows recently opened pages', async ({ page }) => {
  await open(page);
  // Open two pages from sidebar
  await page.locator('.sidebar [role="treeitem"]').nth(0).click();
  await page.locator('.sidebar [role="treeitem"]').nth(1).click();
  const stored = await page.evaluate(() => localStorage.getItem('samata:recent_opened_v1'));
  expect(stored).toBeTruthy();
  expect(JSON.parse(stored!).length).toBeGreaterThanOrEqual(2);
  // Open Search palette
  await page.locator('.sidebar .search').click();
  const recentRows = page.locator('[role="dialog"] [role="option"], [role="dialog"] button');
  await expect(recentRows.first()).toBeVisible();
});

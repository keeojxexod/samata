import { test, expect, open } from './fixtures';

test('Search by page content with snippet highlight, save as page, and trash safely', async ({ page }) => {
  await open(page);

  // 1. Open search dialog with Ctrl+K
  await page.keyboard.press('Control+k');
  const searchModal = page.locator('.modal');
  await expect(searchModal).toBeVisible({ timeout: 10000 });

  // 2. Type a body-only search term ('Mitochondria' is inside 'Cell vocabulary' body, NOT its title)
  const searchInput = searchModal.locator('input');
  await searchInput.fill('Mitochondria');
  await page.waitForTimeout(300);

  // 3. Search result should find 'Cell vocabulary' with highlighted snippet <mark>
  const hitRow = searchModal.locator('button.hit', { hasText: 'Cell vocabulary' });
  await expect(hitRow).toBeVisible({ timeout: 5000 });
  const mark = hitRow.locator('.hit-snippet mark');
  await expect(mark).toHaveText('Mitochondria');

  // 4. Command row "Create page with results" should appear in the results list
  const searchPageCmd = searchModal.locator('button.hit', { hasText: 'Mitochondria' }).filter({ hasText: /results|результат/i });
  await expect(searchPageCmd).toBeVisible({ timeout: 5000 });
  // It comes last, after the other Create actions.
  await expect(searchModal.locator('.results button.hit').last()).toHaveText(/results|результат/i);
  // Section headings read as quiet labels: no filled band behind them.
  await expect(searchModal.locator('.results .group-label').first()).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');

  // 5. Click the command row
  await searchPageCmd.click();

  // Search modal should close
  await expect(searchModal).toHaveCount(0);

  // 6. New page with title 'Mitochondria' should be opened
  await expect(page.locator('h1.title')).toHaveText('Mitochondria', { timeout: 10000 });

  // 7. The page should have an embedded database block for All Pages
  const dbBlock = page.locator('.database-block');
  await expect(dbBlock).toBeVisible({ timeout: 10000 });

  // 8. Filter chip for page content should be visible and rows populated immediately without empty-flash
  const filterChips = dbBlock.locator('.chip');
  await expect(filterChips.first()).toBeVisible({ timeout: 10000 });
  await expect(dbBlock.locator('.td', { hasText: 'Cell vocabulary' })).toBeVisible({ timeout: 5000 });

  // 9. Row count indicator should reflect filtered results (finding the 1 matching page)
  const countEl = dbBlock.locator('.count');
  await expect(countEl).toBeVisible({ timeout: 10000 });
  await expect(countEl).toContainText('1');

  // 10. Clearing filters should work without freezing and show all rows
  const clearBtn = dbBlock.locator('.clear');
  await expect(clearBtn).toBeVisible();
  await clearBtn.click();
  await page.waitForTimeout(500);

  // UI should be fully responsive
  await expect(page.locator('h1.title')).toBeVisible();

  // 11. Trashing a page should work cleanly without UI glitch or crash
  const moreBtn = page.locator('header.titlebar button[data-tip="More actions"], header.titlebar button[data-tip="Другие действия"]');
  if (await moreBtn.isVisible()) {
    await moreBtn.click();
    const trashItem = page.locator('.menu button', { hasText: /trash|корзин/i });
    if (await trashItem.isVisible()) {
      await trashItem.click();
      await page.waitForTimeout(500);
      // App should cleanly navigate away from the trashed page without errors
      await expect(page.locator('h1.title')).not.toHaveText('Mitochondria');
    }
  }
});

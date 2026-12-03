import { test, expect, open } from './fixtures';

test('app settings expose close-to-tray, auto-update, update check, and wake indicator', async ({ page }) => {
  await open(page);

  // Open Settings from the sidebar footer.
  await page.locator('.sidebar .foot-btn[aria-label="Settings"]').click();
  const dialog = page.getByRole('dialog', { name: 'Settings' });
  await expect(dialog).toBeVisible();

  // Navigate to App & Updates section and ensure active nav item has no outline box-shadow border.
  const appNav = dialog.locator('.settings-nav-item', { hasText: 'App & Updates' });
  await appNav.click();
  await expect(appNav).toHaveCSS('box-shadow', 'none');

  const traySwitch = dialog.getByRole('switch', { name: 'Minimize to tray on close' });
  await expect(traySwitch).toBeVisible();
  await expect(traySwitch).toHaveAttribute('aria-checked', 'true');
  await traySwitch.click();
  await expect(traySwitch).toHaveAttribute('aria-checked', 'false');

  const autoUpdateSwitch = dialog.getByRole('switch', { name: 'Automatic updates' });
  await expect(autoUpdateSwitch).toBeVisible();
  await expect(autoUpdateSwitch).toHaveAttribute('aria-checked', 'true');
  await autoUpdateSwitch.click();
  await expect(autoUpdateSwitch).toHaveAttribute('aria-checked', 'false');

  // Verify settings persist in localStorage after debounce.
  await page.waitForTimeout(350);
  const stored = await page.evaluate(() => JSON.parse(localStorage.getItem('samata.prefs.v1') || '{}'));
  expect(stored.closeToTray).toBe(false);
  expect(stored.autoUpdate).toBe(false);

  // Simulate finding an available update and verify Settings updates cleanly.
  await page.evaluate(() => {
    (window as any).__mockUpdate = {
      version: '3.1.0',
      notes: 'Improvements',
      url: 'https://github.com/keeojxexod/samata/releases/download/v3.1.0/Samata_3.1.0_x64-setup.exe',
      assetName: 'Samata_3.1.0_x64-setup.exe',
      size: 12345678,
      publishedAt: '2026-12-02T00:00:00Z',
      htmlUrl: 'https://github.com/keeojxexod/samata/releases/tag/v3.1.0',
      source: 'github',
    };
  });

  // Verify version/about footer lives inside the left Settings sidebar.
  const navFoot = dialog.locator('.settings-nav .settings-nav-foot');
  await expect(navFoot).toBeVisible();
  await expect(navFoot).toContainText('Samata');

  await dialog.getByRole('button', { name: 'Check for updates' }).first().click();
  await expect(dialog.getByRole('button', { name: 'Install 3.1.0' }).first()).toBeVisible();
  await expect(page.locator('.toast')).toContainText('Samata 3.1.0');

  // Close settings modal.
  await dialog.getByRole('button', { name: 'Close', exact: true }).click();
  await expect(dialog).toBeHidden();
});

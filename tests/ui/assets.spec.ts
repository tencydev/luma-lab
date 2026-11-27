import { test, expect } from "@playwright/test";
import { mockDesktop } from "./desktop-fixture";

test("asset review, exact-version canonical binding and new drafts stay separate", async ({
  page,
}) => {
  await mockDesktop(page, true, true);
  await page.goto("/");
  await page.getByRole("button", { name: "进入项目", exact: true }).click();
  await page.getByRole("button", { name: "权威资产库", exact: true }).click();
  await expect(page.locator(".asset-card")).toHaveCount(1);
  await page.locator(".asset-card").first().click();
  await expect(page.getByRole("region", { name: "资产详情" })).toBeVisible();
  await expect(
    page.getByRole("button", { name: "将当前版本设为权威" }),
  ).toBeDisabled();
  await page.getByRole("button", { name: "提交审核", exact: true }).click();
  await page.getByRole("button", { name: "批准此版本", exact: true }).click();
  await page.getByRole("button", { name: "锁定此版本", exact: true }).click();
  await page.getByRole("button", { name: "将当前版本设为权威" }).click();
  await expect(page.locator(".canonical-controls li")).toHaveText(
    "人物身份V001",
  );
  await page.getByRole("button", { name: "导入新版本", exact: true }).click();
  await page.getByRole("button", { name: "选择图片", exact: true }).click();
  await page
    .getByRole("button", { name: "创建草稿新版本", exact: true })
    .click();
  await expect(page.getByLabel("查看资产版本")).toHaveValue("2");
  await expect(page.locator(".canonical-controls li")).toHaveText(
    "人物身份V001",
  );
  await expect(
    page.getByRole("button", { name: "提交审核", exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "将当前版本设为权威" }),
  ).toBeDisabled();
  await page.getByLabel("查看资产版本").selectOption("1");
  await expect(page.locator(".review-actions")).toContainText("此版本已锁定");
  await page.getByRole("button", { name: "校验原文件", exact: true }).click();
  await expect(page.getByRole("status")).toContainText(
    "V001 文件 SHA-256 校验通过",
  );
  await page.getByRole("button", { name: "Finder 定位", exact: true }).click();
  const calls = await page.evaluate(
    () =>
      (
        window as unknown as {
          __LUMA_TEST_CALLS__: {
            command: string;
            args: Record<string, unknown>;
          }[];
        }
      ).__LUMA_TEST_CALLS__,
  );
  expect(
    calls.findLast((call) => call.command === "reveal_asset")?.args,
  ).toEqual({
    projectId: "11111111-1111-4111-8111-111111111111",
    assetId: "22222222-2222-4222-8222-222222222222",
    version: 1,
  });
  await expect(page.getByRole("alert")).toHaveCount(0);
  await page.locator(".inspector-content").evaluate((element) => {
    element.scrollTop = 0;
  });
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.screenshot({
    path: "test-results/asset-library.png",
    fullPage: true,
  });
  await page.setViewportSize({ width: 920, height: 640 });
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBeTruthy();
});

test("offline cache remains inspectable while all material writes are disabled", async ({
  page,
}) => {
  await mockDesktop(page, true, true, true);
  await page.goto("/");
  await page.getByRole("button", { name: "查看缓存", exact: true }).click();
  await page.getByRole("button", { name: "权威资产库", exact: true }).click();
  await expect(page.locator(".asset-card")).toHaveCount(1);
  await page.locator(".asset-card").first().click();
  await expect(page.getByRole("region", { name: "资产详情" })).toBeVisible();
  for (const name of [
    "导入资产",
    "提交审核",
    "导入新版本",
    "校验原文件",
    "Finder 定位",
    "将当前版本设为权威",
  ]) {
    await expect(
      page.getByRole("button", { name, exact: true }),
    ).toBeDisabled();
  }
  const calls = await page.evaluate(
    () =>
      (window as unknown as { __LUMA_TEST_CALLS__: { command: string }[] })
        .__LUMA_TEST_CALLS__,
  );
  expect(
    calls.some((call) =>
      [
        "import_asset",
        "set_asset_status",
        "set_canonical_asset",
        "asset_preview",
      ].includes(call.command),
    ),
  ).toBeFalsy();
});

test("asset search and category filters are real controls", async ({
  page,
}) => {
  await mockDesktop(page, true, true);
  await page.goto("/");
  await page.getByRole("button", { name: "进入项目", exact: true }).click();
  await page.getByRole("button", { name: "权威资产库", exact: true }).click();
  await page.getByLabel("搜索资产").fill("does not exist");
  await expect(
    page.getByRole("heading", { name: "没有匹配的资产" }),
  ).toBeVisible();
  await page.getByLabel("搜索资产").fill("");
  await expect(page.locator(".asset-card")).toHaveCount(1);
  await page.getByLabel("按资产类型筛选").selectOption("Location");
  await expect(page.locator(".asset-card")).toHaveCount(0);
  await page.getByLabel("按资产类型筛选").selectOption("Character");
  await expect(page.locator(".asset-card")).toHaveCount(1);
});

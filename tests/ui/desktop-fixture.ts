import type { Page } from "@playwright/test";
import { readFileSync } from "node:fs";

export async function mockDesktop(
  page: Page,
  populated = false,
  withAssets = false,
  offline = false,
) {
  const preview = `data:image/jpeg;base64,${readFileSync(new URL("./thumbnail.jpg", import.meta.url)).toString("base64")}`;
  await page.addInitScript(
    ({ populated, withAssets, preview, offline }) => {
      // These fixtures exist only inside the browser test process, never in the application.
      const calls: { command: string; args: Record<string, unknown> }[] = [];
      Object.defineProperty(window, "__LUMA_TEST_CALLS__", { value: calls });
      const project = {
        project_id: "11111111-1111-4111-8111-111111111111",
        name: "界面测试项目",
        root: "/tmp/luma-ui-fixture",
        available: !offline,
        last_opened: "2026-11-10T10:00:00Z",
        created_at: "2026-11-10T10:00:00Z",
        settings: {
          project_type: "film",
          aspect_ratio: "16:9",
          fps: 24,
          width: 1920,
          height: 1080,
          template: "standard",
        },
      };
      let projects = populated ? [project] : [];
      const version = {
        version: 1,
        relative_path: "02_Assets/Characters/test/V001.png",
        thumbnail_path: ".lumalab/metadata/test-thumb.jpg",
        checksum: "a".repeat(64),
        status: "DRAFT",
        created_at: project.created_at,
        width: 320,
        height: 320,
        byte_size: 8192,
      };
      const assets = withAssets
        ? [
            {
              asset_id: "22222222-2222-4222-8222-222222222222",
              project_id: project.project_id,
              asset_type: "Character",
              name: "测试参考资产",
              description: "浏览器测试专用参考，非生产项目素材。",
              created_at: project.created_at,
              updated_at: project.created_at,
              versions: [version],
              canonical_bindings: [] as {
                attribute: string;
                version: number;
              }[],
            },
          ]
        : [];
      Object.defineProperty(window, "__TAURI_INTERNALS__", {
        value: {
          invoke: async (
            command: string,
            args: Record<string, unknown> = {},
          ) => {
            calls.push({ command, args: structuredClone(args) });
            if (command === "list_projects") return structuredClone(projects);
            if (command === "plugin:dialog|open")
              return "/tmp/luma-ui-fixture.png";
            if (command === "create_project") {
              const created = {
                ...project,
                name: args.name,
                settings: args.settings,
              };
              projects = [created as typeof project];
              return structuredClone(created);
            }
            if (command === "open_project") return structuredClone(projects[0]);
            if (command === "get_asset_shots") return { items: [], total: 0 };
            if (command === "list_assets") {
              const filtered = assets.filter(
                (asset) =>
                  (!args.query || asset.name.includes(String(args.query))) &&
                  (!args.assetType || asset.asset_type === args.assetType),
              );
              return structuredClone({
                items: filtered.slice(
                  Number(args.offset ?? 0),
                  Number(args.offset ?? 0) + Number(args.limit ?? 24),
                ),
                total: filtered.length,
              });
            }
            const asset = assets.find((item) => item.asset_id === args.assetId);
            if (command === "get_asset" && asset) return structuredClone(asset);
            if (command === "asset_preview") return preview;
            if (command === "set_asset_status" && asset) {
              asset.versions.find(
                (item) => item.version === args.version,
              )!.status = String(args.status);
              return structuredClone(asset);
            }
            if (command === "set_canonical_asset" && asset) {
              asset.canonical_bindings = [
                {
                  attribute: String(args.attribute),
                  version: Number(args.version),
                },
              ];
              return structuredClone(asset);
            }
            if (command === "import_asset") {
              if (asset) {
                asset.versions.unshift({
                  ...version,
                  version: asset.versions.length + 1,
                  status: "DRAFT",
                  checksum: "b".repeat(64),
                });
                return structuredClone(asset);
              }
              const created = {
                asset_id: "33333333-3333-4333-8333-333333333333",
                project_id: project.project_id,
                asset_type: String(args.assetType),
                name: String(args.name),
                description: String(args.description),
                created_at: project.created_at,
                updated_at: project.created_at,
                versions: [{ ...version }],
                canonical_bindings: [],
              };
              assets.push(created);
              return structuredClone(created);
            }
            if (command === "resolve_asset")
              return {
                path: "/tmp/luma-ui-fixture.png",
                checksum: version.checksum,
                status: "LOCKED",
                version: args.version,
              };
            if (command === "reveal_asset") return null;
            throw new Error(`Unmocked desktop command: ${command}`);
          },
        },
      });
    },
    { populated, withAssets, preview, offline },
  );
}

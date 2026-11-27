import type { Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { mockDesktop } from "./desktop-fixture";
import type { Asset } from "../../src/AssetLibrary";
import type { Shot, ShotObject } from "../../src/shot-types";

export type ShotTestCall = { command: string; args: Record<string, unknown> };
export type ShotTestState = {
  shot: Shot | null;
  calls: ShotTestCall[];
  failNext: string;
};

declare global {
  interface Window {
    __SHOT_TEST__: ShotTestState;
  }
}

// Browser-only IPC simulation. No Rust, filesystem import or native dialog is exercised.
export async function mockShotDesktop(page: Page) {
  await mockDesktop(page, true);
  const preview = `data:image/jpeg;base64,${readFileSync(new URL("./thumbnail.jpg", import.meta.url)).toString("base64")}`;
  await page.addInitScript(
    ({ preview }) => {
      const environment = window as unknown as {
        __TAURI_INTERNALS__: {
          invoke: (
            command: string,
            args?: Record<string, unknown>,
          ) => Promise<unknown>;
        };
      };
      const original = environment.__TAURI_INTERNALS__.invoke;
      const projectId = "11111111-1111-4111-8111-111111111111";
      const shotId = "55555555-5555-4555-8555-555555555555";
      const baseId = "66666666-6666-4666-8666-666666666666";
      const now = "2026-11-10T10:00:00Z";
      const state: ShotTestState = {
        shot: JSON.parse(sessionStorage.getItem("shot-ipc-fixture") ?? "null"),
        calls: [],
        failNext: "",
      };
      window.__SHOT_TEST__ = state;
      const assetVersion = (version: number, status: string) => ({
        version,
        status,
        relative_path: `02_Assets/fixture/V00${version}.png`,
        thumbnail_path: ".lumalab/metadata/fixture.jpg",
        checksum: "a".repeat(64),
        created_at: now,
        width: 320,
        height: 320,
        byte_size: 8192,
      });
      const reference: Asset = {
        asset_id: "22222222-2222-4222-8222-222222222222",
        project_id: projectId,
        asset_type: "Character",
        name: "已有角色参考",
        description: "权威V002，不是最新V003",
        created_at: now,
        updated_at: now,
        versions: [
          assetVersion(1, "LOCKED"),
          assetVersion(2, "APPROVED"),
          assetVersion(3, "DRAFT"),
        ],
        canonical_bindings: [{ attribute: "identity", version: 2 }],
      };
      const mask: Asset = {
        ...reference,
        asset_id: "77777777-7777-4777-8777-777777777777",
        asset_type: "Mask",
        name: "已有整帧PNG蒙版",
        canonical_bindings: [],
        versions: [
          { ...assetVersion(1, "APPROVED"), width: 640 },
          assetVersion(2, "APPROVED"),
          assetVersion(3, "DRAFT"),
        ],
      };
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 320;
      const context = canvas.getContext("2d")!;
      context.fillStyle = "white";
      context.fillRect(32, 64, 128, 160);
      const maskPreview = canvas.toDataURL("image/png");
      function persist() {
        sessionStorage.setItem("shot-ipc-fixture", JSON.stringify(state.shot));
        return structuredClone(state.shot);
      }
      environment.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
        state.calls.push({ command, args: structuredClone(args) });
        if (state.failNext === command) {
          state.failNext = "";
          throw new Error(`测试注入失败：${command}`);
        }
        if (
          [
            "list_shots",
            "get_shot",
            "create_shot",
            "import_shot_image",
            "save_shot_scene",
            "set_shot_status",
            "shot_preview",
            "shot_mask_preview",
            "list_binding_assets",
          ].includes(command) &&
          args.projectId !== projectId
        )
          throw new Error("Wrong project in shot IPC fixture");
        if (command === "list_shots") {
          const shot = state.shot;
          const displayed =
            shot?.versions.find((v) => v.version === shot.current_version) ??
            shot?.versions.at(-1);
          return {
            total: shot ? 1 : 0,
            items: shot
              ? [
                  {
                    shot_id: shot.shot_id,
                    code: shot.code,
                    title: shot.title,
                    current_version: shot.current_version,
                    latest_version: shot.versions.at(-1)?.version ?? null,
                    version_count: shot.versions.length,
                    display_version: displayed?.version ?? null,
                    base_asset_id: displayed?.base_asset_id ?? null,
                    base_asset_version: displayed?.base_asset_version ?? null,
                    width: displayed?.width ?? null,
                    height: displayed?.height ?? null,
                    status: displayed?.status ?? null,
                  },
                ]
              : [],
          };
        }
        if (command === "create_shot") {
          state.shot = {
            project_id: projectId,
            shot_id: shotId,
            code: String(args.code),
            title: String(args.title),
            current_version: null,
            base_asset_id: null,
            created_at: now,
            updated_at: now,
            versions: [],
          };
          return persist();
        }
        if (command === "list_binding_assets") {
          const asset = args.attribute === "mask" ? mask : reference;
          return structuredClone({ items: [asset], total: 1 });
        }
        if (command === "shot_preview") return preview;
        if (command === "shot_mask_preview") return maskPreview;
        const shot = state.shot;
        if (
          [
            "get_shot",
            "import_shot_image",
            "save_shot_scene",
            "set_shot_status",
          ].includes(command)
        ) {
          if (!shot || args.shotId !== shot.shot_id)
            throw new Error("Unknown shot in IPC fixture");
          if (command === "get_shot") return structuredClone(shot);
          if (command === "import_shot_image") {
            shot.base_asset_id = baseId;
            shot.versions.push({
              version: 1,
              base_asset_id: baseId,
              base_asset_version: 1,
              width: 320,
              height: 320,
              camera_note: "",
              status: "DRAFT",
              created_at: now,
              objects: [],
            });
          }
          if (command === "save_shot_scene") {
            const source = shot.versions.find(
              (v) => v.version === args.sourceVersion,
            );
            if (!source) throw new Error("Missing source version");
            shot.versions.push({
              ...structuredClone(source),
              version: shot.versions.length + 1,
              status: "DRAFT",
              camera_note: String(args.cameraNote),
              objects: structuredClone(args.objects as ShotObject[]),
            });
          }
          if (command === "set_shot_status") {
            const version = shot.versions.find(
              (v) => v.version === args.version,
            );
            if (
              !version ||
              !(
                (version.status === "DRAFT" && args.status === "REVIEW") ||
                (version.status === "REVIEW" && args.status === "APPROVED")
              )
            )
              throw new Error("Invalid review transition");
            version.status = String(args.status);
            if (args.status === "APPROVED")
              shot.current_version = version.version;
          }
          return persist();
        }
        return original(command, args);
      };
    },
    { preview },
  );
}

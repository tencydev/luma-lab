mod assets;
mod layout;
pub mod mcp;
pub mod revisions;
mod shots;
mod storage;
use assets::{Asset, AssetPage, ResolvedAsset};
use revisions::{
    PreparedRevisionPlan, RevisionPlan, RevisionPlanConfirmation, RevisionPlanPage, RevisionPlanRequest,
};
use shots::{ReferencePage, Shot, ShotObject, ShotPage, ShotReferenceBundle};
use std::path::Path;
pub use storage::{Project, Settings, Storage};
use tauri::Manager;

#[tauri::command]
async fn list_projects(service: tauri::State<'_, Storage>) -> Result<Vec<Project>, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.list())
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn create_project(
    service: tauri::State<'_, Storage>,
    parent: String,
    name: String,
    settings: Settings,
) -> Result<Project, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.create(Path::new(&parent), &name, settings)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn open_project(
    service: tauri::State<'_, Storage>,
    root: String,
    expected_id: Option<String>,
) -> Result<Project, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.open(Path::new(&root), expected_id.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn reveal_project(
    service: tauri::State<'_, Storage>,
    project_id: String,
) -> Result<(), String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = service.resolve(&project_id, ".lumalab/project.json")?;
        std::process::Command::new("/usr/bin/open")
            .arg("-R")
            .arg(path.parent().unwrap().parent().unwrap())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn list_assets(
    service: tauri::State<'_, Storage>,
    project_id: String,
    offset: Option<usize>,
    limit: Option<usize>,
    query: Option<String>,
    asset_type: Option<String>,
) -> Result<AssetPage, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.list_assets(
            &project_id,
            offset.unwrap_or(0),
            limit.unwrap_or(24),
            query.as_deref().unwrap_or(""),
            asset_type.as_deref().unwrap_or(""),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn get_asset(
    service: tauri::State<'_, Storage>,
    project_id: String,
    asset_id: String,
) -> Result<Asset, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.get_asset(&project_id, &asset_id))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn import_asset(
    service: tauri::State<'_, Storage>,
    project_id: String,
    source: String,
    name: String,
    asset_type: String,
    description: String,
    asset_id: Option<String>,
) -> Result<Asset, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.import_asset(
            &project_id,
            Path::new(&source),
            &name,
            &asset_type,
            &description,
            asset_id.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn set_asset_status(
    service: tauri::State<'_, Storage>,
    project_id: String,
    asset_id: String,
    version: u32,
    status: String,
) -> Result<Asset, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.set_asset_status(&project_id, &asset_id, version, &status)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn set_canonical_asset(
    service: tauri::State<'_, Storage>,
    project_id: String,
    asset_id: String,
    version: u32,
    attribute: String,
) -> Result<Asset, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.set_canonical_asset(&project_id, &asset_id, version, &attribute)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn resolve_asset(
    service: tauri::State<'_, Storage>,
    project_id: String,
    asset_id: String,
    version: u32,
) -> Result<ResolvedAsset, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.resolve_asset(&project_id, &asset_id, version)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn asset_preview(
    service: tauri::State<'_, Storage>,
    project_id: String,
    asset_id: String,
    version: u32,
) -> Result<String, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.asset_preview(&project_id, &asset_id, version)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn reveal_asset(
    service: tauri::State<'_, Storage>,
    project_id: String,
    asset_id: String,
    version: u32,
) -> Result<(), String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let resolved = service.resolve_asset(&project_id, &asset_id, version)?;
        let status = std::process::Command::new("/usr/bin/open")
            .arg("-R")
            .arg(resolved.path)
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("Finder 定位失败".into())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_shots(
    service: tauri::State<'_, Storage>,
    project_id: String,
    offset: Option<usize>,
    limit: Option<usize>,
    query: Option<String>,
) -> Result<ShotPage, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.list_shots(
            &project_id,
            offset.unwrap_or(0),
            limit.unwrap_or(24),
            query.as_deref().unwrap_or(""),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn get_shot(
    service: tauri::State<'_, Storage>,
    project_id: String,
    shot_id: String,
) -> Result<Shot, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.get_shot(&project_id, &shot_id))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn get_shot_reference_bundle(
    service: tauri::State<'_, Storage>,
    project_id: String,
    shot_id: String,
) -> Result<ShotReferenceBundle, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.get_shot_reference_bundle(&project_id, &shot_id)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn prepare_revision_plan(
    service: tauri::State<'_, Storage>,
    request: RevisionPlanRequest,
) -> Result<PreparedRevisionPlan, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.prepare_revision_plan(request))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn create_revision_plan(
    service: tauri::State<'_, Storage>,
    plan_id: String,
    request: RevisionPlanRequest,
) -> Result<RevisionPlan, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.create_revision_plan(&plan_id, request))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn get_revision_plan(
    service: tauri::State<'_, Storage>,
    project_id: String,
    plan_id: String,
) -> Result<RevisionPlan, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.get_revision_plan(&project_id, &plan_id))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn list_revision_plans(
    service: tauri::State<'_, Storage>,
    project_id: String,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<RevisionPlanPage, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.list_revision_plans(&project_id, offset.unwrap_or(0), limit.unwrap_or(24))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn confirm_revision_plan(
    service: tauri::State<'_, Storage>,
    confirmation: RevisionPlanConfirmation,
) -> Result<RevisionPlan, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.confirm_revision_plan(confirmation))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn cancel_revision_plan(
    service: tauri::State<'_, Storage>,
    project_id: String,
    plan_id: String,
) -> Result<RevisionPlan, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.cancel_revision_plan(&project_id, &plan_id)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn create_shot(
    service: tauri::State<'_, Storage>,
    project_id: String,
    code: String,
    title: String,
) -> Result<Shot, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.create_shot(&project_id, &code, &title))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn import_shot_image(
    service: tauri::State<'_, Storage>,
    project_id: String,
    shot_id: String,
    source: String,
) -> Result<Shot, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.import_shot_image(&project_id, &shot_id, Path::new(&source))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn import_shot_mask(
    service: tauri::State<'_, Storage>,
    project_id: String,
    shot_id: String,
    version: u32,
    source: String,
) -> Result<Asset, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.import_shot_mask(&project_id, &shot_id, version, Path::new(&source))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn save_shot_scene(
    service: tauri::State<'_, Storage>,
    project_id: String,
    shot_id: String,
    source_version: u32,
    camera_note: String,
    objects: Vec<ShotObject>,
) -> Result<Shot, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.save_shot_scene(&project_id, &shot_id, source_version, &camera_note, objects)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn set_shot_status(
    service: tauri::State<'_, Storage>,
    project_id: String,
    shot_id: String,
    version: u32,
    status: String,
) -> Result<Shot, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.set_shot_status(&project_id, &shot_id, version, &status)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn adopt_shot_version(
    service: tauri::State<'_, Storage>,
    project_id: String,
    shot_id: String,
    version: u32,
) -> Result<Shot, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.adopt_shot_version(&project_id, &shot_id, version)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn shot_preview(
    service: tauri::State<'_, Storage>,
    project_id: String,
    shot_id: String,
    version: u32,
) -> Result<String, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.shot_preview(&project_id, &shot_id, version)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn shot_mask_preview(service: tauri::State<'_, Storage>, project_id: String, shot_id: String, version: u32, mask_asset_id: String, mask_asset_version: u32) -> Result<String,String> {
    let service=service.inner().clone();
    tauri::async_runtime::spawn_blocking(move ||service.shot_mask_preview(&project_id,&shot_id,version,&mask_asset_id,mask_asset_version)).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn list_binding_assets(
    service: tauri::State<'_, Storage>,
    project_id: String,
    attribute: String,
    query: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<AssetPage, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.list_binding_assets(
            &project_id,
            &attribute,
            query.as_deref().unwrap_or(""),
            offset.unwrap_or(0),
            limit.unwrap_or(24),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn get_asset_shots(
    service: tauri::State<'_, Storage>,
    project_id: String,
    asset_id: String,
    asset_version: Option<u32>,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<ReferencePage, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.get_asset_shots(
            &project_id,
            &asset_id,
            asset_version,
            offset.unwrap_or(0),
            limit.unwrap_or(24),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let service =
                Storage::new(&app.path().app_data_dir()?).map_err(std::io::Error::other)?;
            app.manage(service);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_projects,
            create_project,
            open_project,
            reveal_project,
            list_assets,
            get_asset,
            import_asset,
            set_asset_status,
            set_canonical_asset,
            resolve_asset,
            asset_preview,
            reveal_asset,
            list_shots,
            get_shot,
            get_shot_reference_bundle,
            prepare_revision_plan,
            create_revision_plan,
            get_revision_plan,
            list_revision_plans,
            confirm_revision_plan,
            cancel_revision_plan,
            create_shot,
            import_shot_image,
            import_shot_mask,
            save_shot_scene,
            set_shot_status,
            adopt_shot_version,
            shot_preview,
            shot_mask_preview,
            list_binding_assets,
            get_asset_shots
        ])
        .run(tauri::generate_context!())
        .expect("LUMA LAB 启动失败");
}

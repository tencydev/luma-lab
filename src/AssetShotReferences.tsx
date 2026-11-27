import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "./ui";
import { vname } from "./shot-types";
export function AssetShotReferences({ projectId, assetId, version, onOpenShot }: {projectId:string;assetId:string;version:number;onOpenShot?:(id:string,version?:number)=>void}) {
 const [page,setPage]=useState<{items:{shot_id:string;code:string;title:string;shot_versions:number[]}[];total:number}>({items:[],total:0});const [offset,setOffset]=useState(0);const [error,setError]=useState("");
 useEffect(()=>setOffset(0),[assetId,version]);
 useEffect(()=>{let current=true;setError("");void invoke<typeof page>("get_asset_shots",{projectId,assetId,assetVersion:version,offset,limit:6}).then(value=>{if(current)setPage(value);}).catch(e=>{if(current)setError(String(e));});return()=>{current=false;};},[projectId,assetId,version,offset]);
 return <section className="asset-shot-references" aria-label="资产关联镜头"><h3>关联镜头 · {page.total}</h3><p className="field-hint">引用当前资产 {vname(version)}，包含历史镜头版本，不代表全部仍在采用。</p>{error?<p className="form-error">{error}</p>:page.items.length?page.items.map(shot=><button key={shot.shot_id} onClick={()=>onOpenShot?.(shot.shot_id,shot.shot_versions.at(-1))}><span>{shot.code} · {shot.shot_versions.slice(-3).map(vname).join(" / ")}</span><Icon name="arrow" size={14}/></button>):<p className="field-hint">尚无镜头引用此版本。</p>}{page.total>6&&<div className="actions"><button disabled={offset===0} onClick={()=>setOffset(Math.max(0,offset-6))}>上一页</button><button disabled={offset+6>=page.total} onClick={()=>setOffset(offset+6)}>下一页</button></div>}</section>;
}

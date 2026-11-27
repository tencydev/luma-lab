import { useEffect, useRef, useState, type PointerEvent } from "react";
import type { ShotObject } from "./shot-types";
import { Icon } from "./ui";
export type Region = Pick<ShotObject,"x"|"y"|"width"|"height">;

export function ShotCanvas({ image, mask, width, height, objects, selectedId, onSelect, onRegion, disabled }: { image: string; mask: string; width: number; height: number; objects: ShotObject[]; selectedId: string; onSelect:(id:string)=>void; onRegion:(box:Region)=>void; disabled:boolean }) {
  const viewport=useRef<HTMLDivElement>(null);
  const frame=useRef<HTMLDivElement>(null);
  const [available,setAvailable]=useState(600);
  const [zoom,setZoom]=useState(1);
  const [drawing,setDrawing]=useState(false);
  const [showMask,setShowMask]=useState(false);
  const start=useRef<{x:number;y:number}|null>(null);
  const [region,setRegion]=useState<Region>();
  useEffect(()=>{ const observer=new ResizeObserver(entries=>setAvailable(entries[0].contentRect.width-32)); observer.observe(viewport.current!);return()=>observer.disconnect(); },[]);
  useEffect(()=>{setShowMask(false);setDrawing(false);setRegion(undefined);start.current=null;},[image]);
  const scale=Math.min(Math.max(available,100)/width,440/height)*zoom;
  function point(event:PointerEvent) {const rect=frame.current!.getBoundingClientRect();return{x:Math.max(0,Math.min(1,(event.clientX-rect.left)/rect.width)),y:Math.max(0,Math.min(1,(event.clientY-rect.top)/rect.height))};}
  function box(event:PointerEvent):Region|undefined {if(!start.current)return;const p=point(event),s=start.current;return{x:Math.min(s.x,p.x),y:Math.min(s.y,p.y),width:Math.abs(p.x-s.x),height:Math.abs(p.y-s.y)};}
  return <section className="shot-canvas"><div className="canvas-toolbar"><div className="actions"><button className={drawing?"primary":""} disabled={disabled||!image} onClick={()=>setDrawing(!drawing)}><Icon name="plus" size={14}/>{drawing?"取消绘制":"绘制区域"}</button><span className="muted">拖动绘制 · 点击框选中对象</span></div><div className="canvas-view-controls"><label><input type="checkbox" checked={showMask} disabled={!mask} onChange={e=>setShowMask(e.target.checked)}/>显示导入遮罩</label><label>缩放<input aria-label="画布缩放" type="range" min="1" max="3" step="0.25" value={zoom} onChange={e=>setZoom(Number(e.target.value))}/><span>{Math.round(zoom*100)}%</span></label></div></div>
    <div className="canvas-viewport" ref={viewport}><div className={drawing?"shot-frame drawing":"shot-frame"} ref={frame} data-testid="shot-frame" style={{width:width*scale,height:height*scale}}
      onPointerDown={event=>{if(!drawing||disabled||!image)return;event.preventDefault();frame.current!.setPointerCapture(event.pointerId);start.current=point(event);setRegion(undefined);}}
      onPointerMove={event=>{if(start.current)setRegion(box(event));}}
      onPointerUp={event=>{const next=box(event);start.current=null;setRegion(undefined);if(next&&next.width*width>=1&&next.height*height>=1){onRegion(next);setDrawing(false);}if(frame.current!.hasPointerCapture(event.pointerId))frame.current!.releasePointerCapture(event.pointerId);}}
      onPointerCancel={()=>{start.current=null;setRegion(undefined);}}>
      {image?<img className="base-image" src={image} alt="当前镜头底图" draggable={false}/>:<div className="preview-placeholder"><Icon name="image" size={32}/><span>预览未就绪；无法绘制区域</span></div>}
      {showMask&&mask&&<img className="mask-overlay" src={mask} alt="选中对象的真实导入遮罩" draggable={false}/>}
      <svg className="object-overlay" viewBox="0 0 1 1" preserveAspectRatio="none" aria-label="手动对象区域">
        {objects.map((object,index)=><g key={object.object_id}><rect className={object.object_id===selectedId?"object-box selected":"object-box"} x={object.x} y={object.y} width={object.width} height={object.height} vectorEffect="non-scaling-stroke" tabIndex={0} role="button" aria-label={`选择对象 ${object.name}`} onPointerDown={event=>{if(!drawing){event.stopPropagation();onSelect(object.object_id);}}} onKeyDown={event=>{if(event.key==="Enter"||event.key===" "){event.preventDefault();onSelect(object.object_id);}}}/><text x={object.x+0.008} y={Math.min(object.y+0.04,0.98)}>{String(index+1).padStart(2,"0")}</text></g>)}
        {region&&<rect className="object-box selected draft-region" x={region.x} y={region.y} width={region.width} height={region.height} vectorEffect="non-scaling-stroke"/>}
      </svg>
    </div></div><div className="canvas-caption"><span>{width} × {height} · 区域按原图比例保存，缩放不改变坐标</span><span>仅手动区域与遮罩，不执行自动识别或生成</span></div>
  </section>;
}

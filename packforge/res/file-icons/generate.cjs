// Regenerate on Windows with Node.js, Playwright and Edge. Cargo embeds the
// checked-in multi-resolution icons. Running the application never needs Node.
const fs = require("node:fs");
const path = require("node:path");
const {chromium} = require("playwright");
const families = ["box", "zipper", "book", "parcel"];
const sizes = [16,20,24,32,40,48,64,96,128,256];

function ico(pngs) {
  const header = Buffer.alloc(6 + sizes.length * 16);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  let offset = header.length;
  pngs.forEach((png,i)=>{
    const at = 6 + 16 * i;
    header[at] = header[at+1] = sizes[i] % 256;
    header.writeUInt16LE(1,at+4);
    header.writeUInt16LE(32,at+6);
    header.writeUInt32LE(png.length,at+8);
    header.writeUInt32LE(offset,at+12);
    offset += png.length;
  });
  return Buffer.concat([header,...pngs]);
}

async function raster({style,index,sizes}) {
  const formats=[
    ["ZIP","#cb6e64"],["7Z","#348d83"],["RAR","#8066b6"],["CSA","#527cbe"],["TAR","#60748a"],
    ["GZ","#468763"],["XZ","#6267af"],["BZ2","#ba713b"],["ZST","#337e98"],["LZ4","#ad587b"],
    ["BR","#b85c53"],["SZ","#9064ae"],["LZH","#7769ad"],["ISO","#417ab0"],["CAB","#3d8492"],
    ["CPIO","#37827b"],["DEB","#a45670"],["RPM","#ae6c42"],["WIM","#565f9f"]
  ];
  function svg(parent,tag,attrs={}){
    const node=document.createElementNS("http://www.w3.org/2000/svg",tag);
    for(const [k,v] of Object.entries(attrs)) node.setAttribute(k,v);
    parent.append(node);return node;
  }
  const mix=(a,b,p)=>"#"+[1,3,5].map(i=>Math.round(parseInt(a.slice(i,i+2),16)*(1-p)+parseInt(b.slice(i,i+2),16)*p).toString(16).padStart(2,"0")).join("");
  let serial=0;
  function paint(parent,style,entry,small){
    const [name,original]=entry;
    const color=original;
    const tint=k=>mix(color,k>0?"#ffffff":"#101524",Math.abs(k));
    const prefix="miolib"+(++serial)+"-";
    const art=svg(parent,"svg",{viewBox:small?"0 0 16 16":"0 0 128 128","aria-hidden":"true","stroke-linejoin":"round","stroke-linecap":"round"});
    const defs=svg(art,"defs");
    function grad(key,colors,dir=[0,0,0,1]){
      const id=prefix+key;
      const g=svg(defs,"linearGradient",{id,x1:dir[0],y1:dir[1],x2:dir[2],y2:dir[3]});
      colors.forEach((c,i)=>svg(g,"stop",{offset:Array.isArray(c)?c[0]:i/(colors.length-1),"stop-color":Array.isArray(c)?c[1]:c}));
      return "url(#"+id+")";
    }
    function rect(x,y,w,h,r,fill,stroke="none",sw=1,parent=art){
      return svg(parent,"rect",{x,y,width:w,height:h,rx:r,fill,stroke,"stroke-width":sw});
    }
    function path(d,fill,stroke="none",sw=1,parent=art){
      return svg(parent,"path",{d,fill,stroke,"stroke-width":sw});
    }
    const line=(d,col,w=1)=>path(d,"none",col,w);
    function stamp(x,y,size,ink,rotate=0){
      const fontSize=name.length===4?size*.79:name.length===2?size*1.075:size;
      const label=svg(art,"text",{x,y,fill:ink,"text-anchor":"middle","font-family":"Segoe UI Variable Display, Segoe UI, Arial, sans-serif","font-weight":"750","font-size":fontSize,"letter-spacing":".4",transform:"rotate("+rotate+" "+x+" "+y+")"});
      label.textContent=name;
    }
    function shadow(dy,blur,opacity){
      const id=prefix+"shadow";
      const filt=svg(defs,"filter",{id,x:"-20%",y:"-25%",width:"140%",height:"150%","color-interpolation-filters":"sRGB"});
      svg(filt,"feGaussianBlur",{stdDeviation:blur});
      return svg(art,"g",{filter:"url(#"+id+")",opacity,transform:"translate(0 "+dy+")"});
    }
    if(small){
      if(style===0){
        rect(1.5,4.5,13,10,1.7,"#eceef1","#9298a2",.8);
        rect(.5,2,15,4.7,1.3,tint(-.24));
        rect(.6,2,14.8,3.8,1.2,tint(.04));
        rect(5,8,6,2,1,"#525761");
      }else if(style===1){
        path("M3 2.5Q3 1 4.5 1H10L14 5V13Q14 15 12 15H4.5Q3 15 3 13.5Z","#f1f2f4","#8e95a1",.8);
        path("M10 1V4Q10 5 11 5H14Z",color);
        rect(5,1,1.5,6.4,.5,"#81858b");
        path("M2.7 9H14.3V13.5Q14.3 15.25 12.5 15.25H4.5Q2.7 15.25 2.7 13.5Z",color);
        rect(6,11.5,5,1,.5,"#ffffffdc");
      }else if(style===2){
        rect(2,1,12,14,2.2,tint(-.34));
        rect(3.1,11.5,10.5,2.6,1.2,"#f3f1ee");
        path("M2 13V3Q2 1 4 1H12Q14 1 14 3V11.5H4Q2 11.5 2 13",color);
        rect(4.4,1,1.1,10.5,.2,tint(-.32));
        rect(7.2,4.3,4.5,1.4,.5,"#fffffff5");
      }else{
        path("M1 4L10 1L15 3.6V12L6 15L1 12Z","#ececef","#787e88",.8);
        path("M1 4L6 6.6V15L1 12Z","#a5a9b1");
        path("M1 4L10 1L15 3.6L6 6.6Z","#fafafa");
        path("M4 3L8 1.7L13 4.2V9L9 10.3V5.5Z",color);
      }
      return;
    }
    const edge="#242a3a44";
    const porcelain=grad("porcelain",["#ffffff","#f9fafc","#e2e5ea"],[.2,0,.7,1]);
    const silver=grad("silver",["#b6bbc5","#f8f9fc","#c9cdd5","#a2a6b1"],[0,0,1,.3]);
    const ink=grad("ink",[tint(.26),color,tint(-.18)],[.1,0,.85,1]);
    if(style===0){
      rect(13,32,102,80,12,"#141b2b","none",0,shadow(3,3.2,.23));
      rect(13,29,102,83,12,grad("rim",["#dbdee5","#b4b9c4"]),edge,1.1);
      rect(13.5,28,101,81.5,11.4,grad("case",["#bdc2ca",[.32,"#fafbfd"],[.65,"#f2f3f6"],"#dfe2e9"]));
      rect(15.1,32,97.8,76.5,10.5,"none","#ffffffb0",1.1);
      rect(13.5,41,101,13,2,grad("fall",["#181b2988","#202b4000"]));
      rect(8.5,19.5,111,26,7.8,tint(-.32),tint(-.36),1);
      rect(8.5,18,111,24,7.7,grad("cap",[tint(.35),[.18,tint(.18)],tint(-.03)],[.1,0,.3,1]),edge,.8);
      rect(9.7,19.2,108.6,21.6,6.8,"none","#ffffff38",1.1);
      line("M17 19.5H111","#ffffff70",1.1);
      rect(45.5,55,37,9.5,4.75,"#ffffff");
      rect(45.5,54,37,9.5,4.75,grad("recess",["#a1a6b1","#f3f5f9"]));
      rect(47.3,55.6,33.4,6.6,3.3,grad("slot",["#2a2f39","#555b67"]));
      stamp(64,94,25,tint(-.59));
    }else if(style===1){
      const page="M31 8H81Q85 8 88 11L107 30Q110 33 110 38V108Q110 119 99 119H30Q18 119 18 107V20Q18 8 31 8Z";
      path(page,"#152135","none",0,shadow(2.8,2.7,.22));
      path(page,porcelain,edge,1.1);
      path("M81 9V26Q81 38 92 38H109V35L84 9Z",grad("flapshade",["#34425504","#34425526"]));
      path("M82 8.4Q85 8.4 88 11.4L106.6 30Q109.4 32.6 109.6 35H92Q82 35 82 25Z",grad("fold",[tint(.63),tint(.1)],[.8,0,.1,1]),"#00000012",.8);
      rect(37,8.5,8,35,0,"#d0d3d9");
      for(let k=0;k<8;k++)rect(37+(k%2)*3.8,9+k*4.2,4.5,3.35,.85,"#747985");
      rect(34.2,39.2,13.6,14,4,"#8d94a2");
      rect(35,39.6,12,11,3.5,silver);
      rect(33.3,45,15.4,23,5,"#151a26","none",0,shadow(1.5,1.7,.2));
      rect(34,44,14,22,4,silver,"#676c76",1.15);
      rect(37.5,53.5,7,8.6,1.9,"#f6f7fa","#969ba7",.9);
      rect(39.3,41,3.4,7.8,1.7,"#717784");
      path("M18 74H110V108Q110 119 99 119H30Q18 119 18 107Z",ink,edge,.85);
      line("M19 75H109","#ffffff50",1);
      stamp(64,105.5,26,"#fff");
    }else if(style===2){
      rect(17,11,95,106,10,"#1a1724","none",0,shadow(2.8,2.8,.25));
      rect(17,22,95,96,10,tint(-.37),edge);
      path("M30 93H108V113.5H30C17 113.5 17 93 30 93Z",grad("paper",["#9496a1","#e5e1dd","#fffdfa"]));
      line("M30 109.5H107M32 105.5H107","#a79b8c4d",.75);
      path("M17 106V21Q17 9 29 9H102Q112 9 112 19V91Q112 99 104 99H29Q20 99 17 106Z",ink,edge,1);
      path("M17 106V21Q17 9 29 9H37V99H29Q20 99 17 106Z",grad("spine",[tint(-.28),[.25,tint(.19)],[.8,color],tint(-.08)],[0,0,1,0]));
      line("M37.5 10V98",tint(-.24),1.4);
      line("M39 10V98","#ffffff30",1.15);
      line("M29 10.5H102Q110.5 10.5 110.5 19","#ffffff55",1.25);
      line("M18 28.5Q26 27 36 27M18 80.5Q27 79 36 79","#fff7e5b0",2.5);
      path("M78 99H93V121L85.5 116L78 121Z",grad("ribbon",[tint(-.57),tint(-.18)]));
      stamp(74,63,24,"#fff");
    }else{
      const base="M9 34Q9 30 14 28L78 10Q82 9 86 11L115 25Q119 27 119 32V93Q119 98 114 100L49 119Q45 120 41 118L13 104Q9 102 9 97Z";
      path(base,"#172336","none",0,shadow(2.5,2.6,.21));
      path(base,grad("side",["#d0d4dc","#9da5b2"],[0,.1,.5,1]),edge,1);
      path("M44 47L119 26.8V93Q119 98 114 100L49 119Q46 120 44 119Z",grad("front",["#fcfcfd","#dadfe6"],[.35,.1,.65,1]),"#41465827",.85);
      path("M9.8 30.7Q11 29 14 28L78 10Q82 9 86 11L115 25Q118 26 118.5 28L45 49Z",porcelain,edge,.8);
      line("M44.7 49.5V117.5M46 49.5L118 29","#ffffffb0",1.2);
      path("M25 39L98 17.1L107 21.2L33.8 43.4V68L25 63.5Z",tint(-.2));
      path("M25 38.8L98 17L107 21.3L33.8 43.2Z",tint(.35));
      path("M35.5 21.9L59 15.3L95.2 34.8L71.5 41.6Z",tint(.26));
      path("M71.5 41.6L95.2 34.8V58.2L71.5 65Z",ink);
      line("M73 42.3L94 36.3","#ffffff50",1.2);
      stamp(82,91,23,"#404753",-16);
    }
  }

  const entry=formats[index];
  if (!entry) return null;
  const images=[];
  for (const size of sizes) {
    const holder=document.createElement('div');
    paint(holder,style,entry,size<=24);
    const art=holder.firstChild;
    // Supersample the vector master, not a larger icon with different detail.
    const pixels=size*(size>=96 ? 2 : 4);
    art.setAttribute("width",pixels);
    art.setAttribute("height",pixels);
    const src=new XMLSerializer().serializeToString(art);
    const img=new Image();
    img.src="data:image/svg+xml;charset=utf-8,"+encodeURIComponent(src);
    await img.decode();
    const canvas=document.createElement("canvas");
    canvas.width=canvas.height=size;
    const ctx=canvas.getContext("2d");
    ctx.imageSmoothingQuality="high";
    ctx.drawImage(img,0,0,size,size);
    images.push(canvas.toDataURL("image/png").split(",")[1]);
  }
  return [entry[0].toLowerCase(),images];
}

(async()=>{
  const browser=await chromium.launch({channel:"msedge",headless:true});
  try {
    const page=await browser.newPage();
    for (const [style,name] of families.entries()) {
      const dir=path.join(__dirname,name);
      fs.mkdirSync(dir,{recursive:true});
      for (let index=0;;index++) {
        const result=await page.evaluate(raster,{style,index,sizes});
        if (!result) break;
        const [ext,pngs]=result;
        fs.writeFileSync(path.join(dir,ext+".ico"),ico(pngs.map(p=>Buffer.from(p,"base64"))));
      }
      console.log(name);
    }
  } finally {
    await browser.close();
  }
})();

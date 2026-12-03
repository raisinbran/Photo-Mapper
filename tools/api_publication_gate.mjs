// Text-only pre-publication checks for an already verified public parent.
export function apiPublicationGate() {
  const oid = /^[0-9a-f]{40}$/;
  const safe = /^(?:noreply@github\.com|[a-z0-9_.+-]+@(?:users\.)?noreply\.github\.com)$/i;
  const check = (ok, rule) => { if (!ok) throw new Error("Publication blocked: " + rule); };
  function bytes(s) {
    check(typeof s === "string", "text required");
    const b = [];
    for (const ch of s) {
      const n = ch.codePointAt(0);
      check(n < 0xd800 || n > 0xdfff, "invalid Unicode");
      if (n < 128) b.push(n);
      else if (n < 2048) b.push(192 | n >> 6, 128 | n & 63);
      else if (n < 65536) b.push(224 | n >> 12, 128 | n >> 6 & 63, 128 | n & 63);
      else b.push(240 | n >> 18, 128 | n >> 12 & 63, 128 | n >> 6 & 63, 128 | n & 63);
    }
    check(b.length <= 32 * 1024 * 1024, "inspection limit");
    return b;
  }
  function text(s) {
    bytes(s);
    check(!/\p{C}/u.test(s.replace(/[\t\n\r\f]/g, "")), "uninspectable text");
    for (const m of s.matchAll(/[\p{L}\p{N}_.!#$%&'*+/=?^`{|}~-]+@[\p{L}\p{N}_.-]+\.\p{L}{2,}/giu))
      check(safe.test(m[0].replace(/\.+$/, "")), "email rule");
    check(!/^[ \t]*(?:co[- ]?authored|authored|generated|ai[- ]generated|assisted|ai[- ]assisted|signed[- ]off|written|reviewed|tested|acked|reported|suggested|committed|attributed)[- ]by[ \t]*:/im.test(s.replace(/\r\n|[\r\f\u2028\u2029]/g, "\n")), "attribution rule");
    check(!/(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|-----BEGIN [A-Z ]*PRIVATE KEY-----|AIza[0-9A-Za-z_-]{30,})/.test(s), "credential rule");
  }
  // Git's object identifier binds the exact UTF-8 bytes sent to the API.
  function blobId(s) {
    const data = bytes(s), a = bytes("blob " + data.length + "\0").concat(data);
    const len = a.length * 8, rol = (x, n) => x << n | x >>> (32 - n);
    a.push(128);
    while (a.length % 64 !== 56) a.push(0);
    for (let j = 7; j >= 0; j--) a.push(Math.floor(len / 2 ** (8 * j)) & 255);
    let h = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    for (let i = 0; i < a.length; i += 64) {
      const w = [];
      for (let j = 0; j < 16; j++) { const p = i + j * 4; w[j] = a[p] << 24 | a[p+1] << 16 | a[p+2] << 8 | a[p+3]; }
      for (let j = 16; j < 80; j++) w[j] = rol(w[j-3]^w[j-8]^w[j-14]^w[j-16], 1);
      let [x,y,z,u,v] = h;
      for (let j = 0; j < 80; j++) {
        const f = j < 20 ? (y&z)|(~y&u) : j < 40 ? y^z^u : j < 60 ? (y&z)|(y&u)|(z&u) : y^z^u;
        const k = j < 20 ? 0x5a827999 : j < 40 ? 0x6ed9eba1 : j < 60 ? 0x8f1bbcdc : 0xca62c1d6;
        const t = (rol(x,5)+f+v+k+w[j])|0; v=u;u=z;z=rol(y,30);y=x;x=t;
      }
      h=h.map((n,j)=>(n+[x,y,z,u,v][j])|0);
    }
    return h.map(n=>(n>>>0).toString(16).padStart(8,"0")).join("");
  }
  function path(p) {
    text(p);
    check(p && !p.includes("\\") && p.split("/").every(x=>x && ![".","..",".git"].includes(x.toLowerCase())), "path");
  }
  function entries(tree, id) {
    check(tree.sha===id && tree.truncated===false && Array.isArray(tree.tree), "incomplete tree");
    const m=new Map();
    for (const e of tree.tree) {
      path(e.path); check(oid.test(e.sha), "object ID");
      if(e.type==="tree"){check(e.mode==="040000","tree mode");continue;}
      check(e.type==="blob" && ["100644","100755"].includes(e.mode) && !m.has(e.path),"unsupported entry");
      m.set(e.path,{path:e.path,mode:e.mode,type:"blob",sha:e.sha});
    }
    return m;
  }
  function commit(c,id) {
    check(c.sha===id && oid.test(c.tree?.sha) && Array.isArray(c.parents) && c.parents.every(p=>oid.test(p.sha)),"commit metadata");
    text(c.message);
    for(const person of [c.author,c.committer]){
      check(person && safe.test(person.email),"identity rule");text(person.name);text(person.email);
    }
    for(const key of ["payload","signature"])if(c.verification?.[key]!=null)text(c.verification[key]);
  }
  // The caller verifies the already-public parent tree against trusted prior
  // CI/scan evidence. Only one new commit and regular UTF-8 files are supported.
  // Optional private rules require a configured equivalent or the local hook.
  function prepare(spec,parent,tree) {
    check(!spec.optionalConfig && oid.test(spec.parent) && oid.test(spec.checkedParentTree),"scope");
    commit(parent,spec.parent);
    check(parent.tree.sha===spec.checkedParentTree,"unverified parent tree");
    for(const s of [spec.branch,spec.baseBranch,spec.message,spec.title,spec.body])text(s);
    path(spec.branch);
    check(spec.branch!==spec.baseBranch && /^[A-Za-z0-9][A-Za-z0-9._/-]*$/.test(spec.branch) && !spec.branch.includes("..") && !spec.branch.endsWith(".lock"),"branch");
    const expected=entries(tree,spec.checkedParentTree);
    const seen=new Set();
    const changes=spec.changes.map(e=>{
      path(e.path);text(e.content);
      const mode=e.mode||"100644";
      check(!seen.has(e.path) && ["100644","100755"].includes(mode),"change");
      seen.add(e.path);
      const item={path:e.path,mode,type:"blob",sha:blobId(e.content)};
      expected.set(e.path,item);
      return {...item,content:e.content};
    });
    check(changes.length>0,"empty change");
    const paths=[...expected.keys()].sort();
    check(!paths.some((p,i)=>paths[i+1]?.startsWith(p+"/")),"path collision");
    return {parent:spec.parent,baseBranch:spec.baseBranch,branch:spec.branch,message:spec.message,title:spec.title,body:spec.body,changes,expected:[...expected.values()]};
  }
  function verifyTree(prepared,tree,id) {
    const actual=entries(tree,id);
    check(actual.size===prepared.expected.length && prepared.expected.every(e=>actual.get(e.path)?.sha===e.sha && actual.get(e.path)?.mode===e.mode),"candidate tree differs");
  }
  function verifyCommit(prepared,c,id,treeId) {
    commit(c,id);
    check(c.tree.sha===treeId && c.parents.length===1 && c.parents[0].sha===prepared.parent && c.message===prepared.message,"candidate commit differs");
  }
  return {text,blobId,prepare,verifyTree,verifyCommit};
}

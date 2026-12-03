import { apiPublicationGate } from "./api_publication_gate.mjs";

function testApiPublicationGate(factory) {
  const g=factory();let n=0;
  const assert=ok=>{if(!ok)throw Error("API check test failed");n++;};
  const rejects=fn=>{let blocked=false;try{fn()}catch{blocked=true}assert(blocked)};
  assert(g.blobId("")==="e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
  assert(g.blobId("hello\n")==="ce013625030ba8dba906f756967f9e9ca394464a");
  const privateEmail="fictional"+"@"+"example.invalid", attribution="co-"+"authored-"+"by: fixture";
  for(const value of [privateEmail,"safe\r"+attribution,"gh"+"p_"+"x".repeat(36),"\0","\ud800"])rejects(()=>g.text(value));
  const p="1".repeat(40),old="2".repeat(40),t="3".repeat(40),c="4".repeat(40);
  const identity={name:"fixture",email:"fixture"+"@"+"users.noreply.github.com"};
  const parent={sha:p,tree:{sha:old},parents:[],author:identity,committer:identity,message:"initial"};
  const tree={sha:old,truncated:false,tree:[{path:"README.md",mode:"100644",type:"blob",sha:g.blobId("old\n")}]};
  const spec={parent:p,checkedParentTree:old,baseBranch:"main",branch:"docs/test",message:"docs: test",title:"test",body:"test",changes:[{path:"new.md",content:"safe\n"}]};
  const prepared=g.prepare(spec,parent,tree);assert(prepared.expected.length===2);
  rejects(()=>g.prepare({...spec,changes:[{path:"x",content:privateEmail}]},parent,tree));
  rejects(()=>g.prepare({...spec,checkedParentTree:t},parent,tree));
  rejects(()=>g.prepare(spec,parent,{...tree,truncated:true}));
  rejects(()=>g.prepare({...spec,optionalConfig:true},parent,tree));
  const next={sha:t,truncated:false,tree:prepared.expected};
  g.verifyTree(prepared,next,t);assert(true);
  rejects(()=>g.verifyTree(prepared,{...next,tree:tree.tree},t));
  const candidate={...parent,sha:c,tree:{sha:t},parents:[{sha:p}],message:spec.message};
  g.verifyCommit(prepared,candidate,c,t);assert(true);
  rejects(()=>g.verifyCommit(prepared,{...candidate,message:"different"},c,t));
  rejects(()=>g.verifyCommit(prepared,{...candidate,author:{...identity,email:privateEmail}},c,t));
  return n;
}

console.log(`${testApiPublicationGate(apiPublicationGate)} API publication checks passed`);

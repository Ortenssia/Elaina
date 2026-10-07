//! A Node ACP v1 agent for adapter tests over a real retained process. It
//! verifies the adapter's protocol boundary, not any installed agent.
use crate::interface::{hub_worker::*, new_protocol_id};
use std::{collections::BTreeMap, path::PathBuf};

pub(crate) const ACP_SCRIPT: &str = r#"
import fs from 'node:fs';
const scenario=process.argv[2],log=process.argv[3],envLog=process.argv[4];
fs.writeFileSync(envLog,JSON.stringify({selected:process.env.SELECTED_KEY??null,hidden:process.env.STARDUST_HARNESS_API_KEY??null,ambient:process.env.OPENAI_API_KEY??null}));
let current='opaque-model',pending=null,permission=null,text='';
const option=()=>[{id:'native-model-config',name:'Model',category:'model',type:'select',currentValue:current,options:[{value:'opaque-model',name:'Fixture keyless model'}]}];
const send=v=>process.stdout.write(JSON.stringify(v)+'\n');
const reply=(id,result)=>send({jsonrpc:'2.0',id,result});
const update=u=>send({jsonrpc:'2.0',method:'session/update',params:{sessionId:'actual-native-session',update:u}});
function handle(q){
 fs.appendFileSync(log,JSON.stringify(q)+'\n');
 if(q.method==='initialize')return reply(q.id,{protocolVersion:1,agentCapabilities:{sessionCapabilities:{resume:{},close:{}}}});
 if(q.method==='session/new'||q.method==='session/resume')return reply(q.id,{sessionId:'actual-native-session',configOptions:option()});
 if(q.method==='session/set_config_option'){current=q.params.value;return reply(q.id,{configOptions:option()});}
 if(q.method==='session/close')return reply(q.id,{});
 if(q.method==='session/cancel'){
  if(pending){update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'late cancelled text'}});reply(pending,{stopReason:'cancelled'});pending=null;}
  return;
 }
 if(q.method==='session/prompt'){
  pending=q.id;
  const input=q.params.prompt[0].text;
  if(scenario==='idle-exit'){update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'completed'}});reply(q.id,{stopReason:'end_turn'});pending=null;setTimeout(()=>process.exit(23),100);return;}
  if(input==='split-secret'){
   const key=process.env.SELECTED_KEY;update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'x'.repeat(4096)+key.slice(0,13)}});
   update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:key.slice(13)+' after'}});reply(q.id,{stopReason:'end_turn'});pending=null;return;
  }
  if(input==='held-cancel'){update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'partial'.repeat(800)}});return;}
  if(input==='changed-input'){
   update({sessionUpdate:'tool_call',toolCallId:'changing-call',title:'Edit fixture',status:'in_progress',rawInput:{file:'a.txt'}});
   update({sessionUpdate:'tool_call_update',toolCallId:'changing-call',status:'completed',rawInput:{file:'b.txt'}});return;
  }
  if(input==='permission'){
   update({sessionUpdate:'tool_call',toolCallId:'actual-call',title:'Edit fixture',status:'pending',rawInput:{file:'owned.txt'}});
   update({sessionUpdate:'tool_call_update',toolCallId:'actual-call',status:'in_progress'});
   const options=[{optionId:'native-allow-id',name:'Allow once',kind:'allow_once'},{optionId:'native-deny-id',name:'Reject once',kind:'reject_once'}];
   if(scenario!=='one-shot')options.splice(1,0,{optionId:'native-always-id',name:'Always allow',kind:'allow_always'});
   permission='permission-41';send({jsonrpc:'2.0',id:permission,method:'session/request_permission',params:{sessionId:'actual-native-session',toolCall:{toolCallId:'actual-call'},options}});return;
  }
  update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'literal separator'}});
  reply(q.id,{stopReason:'end_turn'});pending=null;return;
 }
 if(q.id===permission){
  update({sessionUpdate:'tool_call_update',toolCallId:'actual-call',status:'completed',content:[{type:'content',content:{type:'text',text:'native receipt'}}]});
  update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'permission finished'}});
  reply(pending,{stopReason:'end_turn'});permission=null;pending=null;
 }
}
process.stdin.setEncoding('utf8');
process.stdin.on('data',chunk=>{text+=chunk;let i;while((i=text.indexOf('\n'))>=0){const line=text.slice(0,i);text=text.slice(i+1);if(line.trim())handle(JSON.parse(line));}});
process.stdin.on('end',()=>process.exit(0));
"#;

/// The credential the split-secret scenario must never reveal.
pub(crate) const SECRET: &str = "stardust-keyless-probe";

/// A temporary directory with the Node agent, its request log and the
/// environment it saw; removed on drop.
pub(crate) struct NodeAgent {
    pub root: PathBuf,
    pub script: PathBuf,
    pub log: PathBuf,
    pub env: PathBuf,
    pub node: PathBuf,
}
impl Drop for NodeAgent {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
impl NodeAgent {
    pub fn new() -> Self {
        let root = std::env::temp_dir().join(new_protocol_id("worker-acp-test"));
        std::fs::create_dir_all(&root).unwrap();
        let script = root.join("actual-acp.mjs");
        std::fs::write(&script, ACP_SCRIPT).unwrap();
        let node = crate::infra::tool_discovery::find_command("node")
            .expect("Worker adapter tests need Node on PATH");
        Self {
            log: root.join("requests.jsonl"),
            env: root.join("environment.json"),
            root,
            script,
            node,
        }
    }
    /// A launch of the agent in `scenario`; `selected_key` hands it the secret.
    pub fn launch(&self, scenario: &str, selected_key: bool) -> WorkerLaunch {
        let mut env = BTreeMap::new();
        for name in [
            "SystemRoot",
            "SYSTEMROOT",
            "WINDIR",
            "TEMP",
            "TMP",
            "TMPDIR",
        ] {
            if let Ok(value) = std::env::var(name) {
                env.insert(name.to_owned(), value);
            }
        }
        if selected_key {
            env.insert("SELECTED_KEY".into(), SECRET.into());
        }
        WorkerLaunch {
            protocol: WorkerProtocol::Acp {
                model_value: Some("opaque-model".into()),
            },
            command: WorkerCommand {
                program: self.node.clone().into_os_string(),
                args: vec![
                    self.script.clone().into_os_string(),
                    scenario.into(),
                    self.log.clone().into_os_string(),
                    self.env.clone().into_os_string(),
                ],
                cwd: self.root.clone(),
                env,
            },
            secrets: vec![SECRET.into()],
            workspace: self.root.clone(),
            resume: None,
            reasoning: None,
            turn_timeout_seconds: 10,
        }
    }
    pub fn requests(&self) -> Vec<serde_json::Value> {
        std::fs::read_to_string(&self.log)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
}

# Sidecar contract capture

- Captured: 2026-12-30T13:42:24.511Z
- Service: http://127.0.0.1:15449

| Check | Method | Route | Status | OK | Shape |
| --- | --- | --- | --- | --- | --- |
| model-default | GET | /api/model/default | 200 | yes | `{"data":"null","directory":"string"}` |
| info | GET | /api/info | 200 | yes | `{"capabilities":{"persistentPty":"boolean"},"hostname":"string","paths":{"tmp":"string"},"pid":"number","urls":["string"],"version":"string"}` |
| unauthorized | GET | /api/info | 401 | yes | `{"_tag":"string","message":"string"}` |
| providers | GET | /api/provider | 200 | yes | `{"data":["undefined"],"location":{"directory":"string"}}` |
| models | GET | /api/model | 200 | yes | `{"data":["undefined"],"location":{"directory":"string"}}` |
| agents | GET | /api/agent | 200 | yes | `{"data":[{"description":"string","hidden":"boolean","id":"string","mode":"string","name":"string","permissions":"array","request":{"body":"object","headers":"ob` |
| config | GET | /api/config | 200 | yes | `[{"path":"string","type":"string"}]` |
| session-list | GET | /api/session | 200 | yes | `{"cursor":{"next":"null","previous":"null"},"data":["undefined"]}` |
| session-create-parent | POST | /api/session | 200 | yes | `{"data":{"agent":"string","cost":"number","id":"string","location":{"directory":"string"},"metadata":{"axcode.mode":"string"},"model":{"id":"string","providerID` |
| session-create-child | POST | /api/session | 200 | yes | `{"data":{"agent":"string","cost":"number","id":"string","location":{"directory":"string"},"metadata":{"axcode.mode":"string","axcode.subagent.allow":"array"},"m` |
| session-get | GET | /api/session/ses_contract_parent_mya6pmgc | 200 | yes | `{"data":{"agent":"string","cost":"number","id":"string","location":{"directory":"string"},"metadata":{"axcode.mode":"string"},"model":{"id":"string","providerID` |
| session-active | GET | /api/session/active | 200 | yes | `{"data":{}}` |
| session-update-metadata | PATCH | /api/session/ses_contract_parent_mya6pmgc | 204 | yes | `"undefined"` |
| session-prompt | POST | /api/session/ses_contract_parent_mya6pmgc/prompt | 200 | yes | `{"data":{"delivery":"string","id":"string","payload":{"text":"string"},"sessionID":"string","time":{"created":"number"},"type":"string"}}` |
| session-wait | POST | /api/experimental/session/ses_contract_parent_mya6pmgc/wait | 204 | yes | `"undefined"` |
| session-messages | GET | /api/session/ses_contract_parent_mya6pmgc/message | 200 | yes | `{"cursor":{"next":"null","previous":"null"},"data":[{"id":"string","text":"string","time":{"created":"number"},"type":"string"}]}` |
| session-context | GET | /api/session/ses_contract_parent_mya6pmgc/context | 200 | yes | `{"data":[{"id":"string","text":"string","time":{"created":"number"},"type":"string"}]}` |
| session-message-get | GET | /api/session/ses_contract_parent_mya6pmgc/message/msg_contract_mya6pmgc | 200 | yes | `{"data":{"id":"string","text":"string","time":{"created":"number"},"type":"string"}}` |
| session-forms | GET | /api/session/ses_contract_parent_mya6pmgc/form | 200 | yes | `{"data":["undefined"]}` |
| session-inbox | GET | /api/session/ses_contract_parent_mya6pmgc/inbox | 200 | yes | `{"data":["undefined"]}` |
| permission-requests | GET | /api/permission/request | 200 | yes | `{"data":["undefined"],"location":{"directory":"string"}}` |
| permission-saved | GET | /api/permission/saved | 200 | yes | `{"data":["undefined"]}` |
| session-permissions | GET | /api/session/ses_contract_parent_mya6pmgc/permission | 200 | yes | `{"data":["undefined"]}` |
| session-fork | POST | /api/session/ses_contract_parent_mya6pmgc/fork | 200 | yes | `{"data":{"agent":"string","cost":"number","fork":{"boundary":{"messageID":"string","type":"string"},"sessionID":"string"},"id":"string","location":{"directory":` |
| session-compact | POST | /api/session/ses_contract_parent_mya6pmgc/compact | 200 | yes | `{"data":{"delivery":"string","id":"string","payload":{},"sessionID":"string","time":{"created":"number"},"type":"string"}}` |
| event-stream | GET | /api/event | 200 | yes | `null` |
| session-delete-child | DELETE | /api/session/ses_contract_child_mya6pmgc | 204 | yes | `"undefined"` |
| session-delete-parent | DELETE | /api/session/ses_contract_parent_mya6pmgc | 204 | yes | `"undefined"` |

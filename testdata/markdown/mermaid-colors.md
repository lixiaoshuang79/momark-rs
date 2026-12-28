# 墨记 · Mermaid 配色样例

## 审核流程

绿色表示通过，橙色表示需要修改。箭头上的文字保留判断结果，黑白打印时也能读懂。

```mermaid
flowchart LR
  A([提交方案]) --> B{审核通过？}
  B -->|是| C[归档]:::ok
  B -->|否| D[退回修改]:::edit
  D --> A
  classDef ok fill:#DCFCE7,stroke:#15803D,color:#14532D,stroke-width:2px
  classDef edit fill:#FFEDD5,stroke:#C2410C,color:#7C2D12
  style B fill:#EDE9FE,stroke:#7C3AED,color:#4C1D95
  linkStyle 1 stroke:#15803D,stroke-width:2px
  linkStyle 2 stroke:#C2410C,stroke-width:2px
```

## 自定义阶段色

图内的 `config` 仅作用于这一张图。`cScale0` 从第一段开始编号，最多可指定 12 项；十六进制色值加引号。

```mermaid
---
config:
  themeVariables:
    cScale0: "#3372C2"
    cScale1: "#9663CB"
    cScale2: "#D17B24"
    cScale3: "#13856B"
---
timeline
  section 起草
    建档 : 收集需求
  section 自审
    校对 : 检查缺项
  section 复核
    审核 : 确认修改
  section 交付
    归档 : 生成终版
```

## 同一张图的八套色板

墨记扩展的色板名写在 Mermaid 代码块内。默认流程图使用 Studio。需要跨编辑器交付时，建议像第一张图一样写 `classDef` 和 `style`。

### studio

```mermaid
---
config:
  theme: studio
---
flowchart LR
  A([开始]) --> B[提交] --> C{通过？}
  C -->|是| D[(存档)]
  C -->|否| E[退回]
```

### monograph

```mermaid
---
config:
  theme: monograph
---
flowchart LR
  A([开始]) --> B[提交] --> C{通过？}
  C -->|是| D[(存档)]
  C -->|否| E[退回]
```

### prism

```mermaid
---
config:
  theme: prism
---
flowchart LR
  A([开始]) --> B[提交] --> C{通过？}
  C -->|是| D[(存档)]
  C -->|否| E[退回]
```

### swiss

```mermaid
---
config:
  theme: swiss
---
flowchart LR
  A([开始]) --> B[提交] --> C{通过？}
  C -->|是| D[(存档)]
  C -->|否| E[退回]
```

### tokyo

```mermaid
---
config:
  theme: tokyo
---
flowchart LR
  A([开始]) --> B[提交] --> C{通过？}
  C -->|是| D[(存档)]
  C -->|否| E[退回]
```

### gruvbox

```mermaid
---
config:
  theme: gruvbox
---
flowchart LR
  A([开始]) --> B[提交] --> C{通过？}
  C -->|是| D[(存档)]
  C -->|否| E[退回]
```

### high-contrast

```mermaid
---
config:
  theme: high-contrast
---
flowchart LR
  A([开始]) --> B[提交] --> C{通过？}
  C -->|是| D[(存档)]
  C -->|否| E[退回]
```

### aurora

```mermaid
---
config:
  theme: aurora
---
flowchart LR
  A([开始]) --> B[提交] --> C{通过？}
  C -->|是| D[(存档)]
  C -->|否| E[退回]
```

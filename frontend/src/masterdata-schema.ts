// 基础资料字段定义（与后端 masterdata KindSpec 对应）
export type FieldType = 'text' | 'number' | 'decimal' | 'bool' | 'select' | 'account'

export interface FieldSchema {
  key: string
  label: string
  type: FieldType
  required?: boolean
  source?: string // select 的数据来源 kind
  span?: number
}

export interface KindSchema {
  kind: string
  label: string
  fields: FieldSchema[]
}

const activeField: FieldSchema = { key: 'is_active', label: '启用', type: 'bool' }

export const KINDS: KindSchema[] = [
  {
    kind: 'groups',
    label: '组',
    fields: [
      { key: 'code', label: '组编号', type: 'text', required: true },
      { key: 'name', label: '组名称', type: 'text', required: true },
      { key: 'remark', label: '备注', type: 'text' },
      activeField,
    ],
  },
  {
    kind: 'styles',
    label: '款式',
    fields: [
      { key: 'style_no', label: '款号', type: 'text', required: true },
      { key: 'name', label: '款式名称', type: 'text', required: true },
      { key: 'category', label: '品类', type: 'text' },
      { key: 'season', label: '季节', type: 'text' },
      { key: 'remark', label: '备注', type: 'text' },
      activeField,
    ],
  },
  {
    kind: 'colors',
    label: '颜色',
    fields: [
      { key: 'code', label: '颜色编号', type: 'text', required: true },
      { key: 'name', label: '颜色名称', type: 'text', required: true },
      activeField,
    ],
  },
  {
    kind: 'sizes',
    label: '尺码',
    fields: [
      { key: 'code', label: '尺码编号', type: 'text', required: true },
      { key: 'name', label: '尺码名称', type: 'text', required: true },
      { key: 'sort_order', label: '排序', type: 'number' },
      activeField,
    ],
  },
  {
    kind: 'processes',
    label: '工序',
    fields: [
      { key: 'code', label: '工序编号', type: 'text', required: true },
      { key: 'name', label: '工序名称', type: 'text', required: true },
      { key: 'default_rate', label: '默认单价', type: 'decimal' },
      activeField,
    ],
  },
  {
    kind: 'materials',
    label: '物料',
    fields: [
      { key: 'code', label: '物料编号', type: 'text', required: true },
      { key: 'name', label: '物料名称', type: 'text', required: true },
      { key: 'spec', label: '规格', type: 'text' },
      { key: 'unit', label: '单位', type: 'text' },
      activeField,
    ],
  },
  {
    kind: 'warehouses',
    label: '仓库',
    fields: [
      { key: 'code', label: '仓库编号', type: 'text', required: true },
      { key: 'name', label: '仓库名称', type: 'text', required: true },
      { key: 'kind', label: '类型（RAW/FINISHED）', type: 'text' },
      activeField,
    ],
  },
  {
    kind: 'suppliers',
    label: '供应商',
    fields: [
      { key: 'code', label: '供应商编号', type: 'text', required: true },
      { key: 'name', label: '供应商名称', type: 'text', required: true },
      { key: 'contact', label: '联系人', type: 'text' },
      { key: 'phone', label: '电话', type: 'text' },
      activeField,
    ],
  },
  {
    kind: 'customers',
    label: '客户',
    fields: [
      { key: 'code', label: '客户编号', type: 'text', required: true },
      { key: 'name', label: '客户名称', type: 'text', required: true },
      { key: 'contact', label: '联系人', type: 'text' },
      { key: 'phone', label: '电话', type: 'text' },
      activeField,
    ],
  },
  {
    kind: 'outsource-factories',
    label: '外协加工方',
    fields: [
      { key: 'code', label: '编号', type: 'text', required: true },
      { key: 'name', label: '名称', type: 'text', required: true },
      { key: 'contact', label: '联系人', type: 'text' },
      { key: 'phone', label: '电话', type: 'text' },
      activeField,
    ],
  },
  {
    kind: 'employees',
    label: '员工',
    fields: [
      { key: 'employee_no', label: '工号（11 位手机号）', type: 'text', required: true },
      { key: 'name', label: '姓名', type: 'text', required: true },
      { key: 'group_id', label: '所属组', type: 'select', source: 'groups' },
      { key: 'account_id', label: '关联登录账号', type: 'account' },
      { key: 'remark', label: '备注', type: 'text' },
      activeField,
    ],
  },
]

export function kindSchema(kind: string): KindSchema | undefined {
  return KINDS.find((k) => k.kind === kind)
}

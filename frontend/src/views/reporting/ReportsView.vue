<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">报工与审核</h2>
    </div>

    <div class="toolbar">
      <el-select v-model="query.status" placeholder="状态" clearable style="width: 140px" @change="load(1)">
        <el-option label="待审核" value="PENDING" />
        <el-option label="已审核" value="REVIEWED" />
      </el-select>
      <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="report_no" label="报工单号" width="150" />
      <el-table-column label="员工" min-width="120">
        <template #default="{ row }">{{ row.employee_name_snapshot }}（{{ row.employee_no_snapshot }}）</template>
      </el-table-column>
      <el-table-column label="工序" min-width="110">
        <template #default="{ row }">{{ row.process_name_snapshot || '—' }}</template>
      </el-table-column>
      <el-table-column prop="qty" label="报工数量" width="100" class-name="num" />
      <el-table-column label="发生时间" width="170">
        <template #default="{ row }">{{ fmtDateTime(row.occurred_at) }}</template>
      </el-table-column>
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="row.status === 'REVIEWED' ? 'success' : 'warning'" size="small">
            {{ row.status === 'REVIEWED' ? '已审核' : '待审核' }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column label="单价" width="110" class-name="num">
        <template #default="{ row }">
          <span v-if="row.rate_amount != null">{{ row.rate_amount }}</span>
          <el-tag v-else-if="row.wage_state === 'PENDING_PRICE'" type="danger" size="small">待定价</el-tag>
          <span v-else class="muted">—</span>
        </template>
      </el-table-column>
      <el-table-column label="合格/返修/报废" width="130" class-name="num">
        <template #default="{ row }">
          <span v-if="row.review_qty_ok != null">
            {{ row.review_qty_ok }}/{{ row.review_qty_rework }}/{{ row.review_qty_scrap }}
          </span>
          <span v-else class="muted">—</span>
        </template>
      </el-table-column>
      <el-table-column label="操作" width="170" fixed="right">
        <template #default="{ row }">
          <el-button v-if="canReview && row.status === 'PENDING'" link type="primary" @click="openReview(row)">
            审核
          </el-button>
          <el-button
            v-if="canManageWage && row.wage_state === 'PENDING_PRICE'"
            link
            type="warning"
            @click="openPrice(row)"
          >
            设置单价
          </el-button>
        </template>
      </el-table-column>
      <template #empty><span class="muted">暂无数据</span></template>
    </el-table>

    <div class="pager">
      <el-pagination
        layout="total, prev, pager, next"
        :total="total"
        :page-size="query.page_size"
        :current-page="query.page"
        @current-change="load"
      />
    </div>

    <!-- 审核 -->
    <el-dialog v-model="reviewDialog" title="报工审核" width="440px">
      <el-form label-width="100px">
        <el-form-item label="报工数量">
          <span class="num">{{ current?.qty }}</span>
        </el-form-item>
        <el-form-item label="合格数量" required>
          <el-input-number v-model="reviewForm.qty_ok" :min="0" />
        </el-form-item>
        <el-form-item label="返修数量" required>
          <el-input-number v-model="reviewForm.qty_rework" :min="0" />
        </el-form-item>
        <el-form-item label="报废数量" required>
          <el-input-number v-model="reviewForm.qty_scrap" :min="0" />
        </el-form-item>
        <el-form-item label="备注"><el-input v-model="reviewForm.remark" /></el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="reviewDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="doReview">提交审核</el-button>
      </template>
    </el-dialog>

    <!-- 设置单价 -->
    <el-dialog v-model="priceDialog" title="设置单价" width="400px">
      <el-form label-width="100px">
        <el-form-item label="计件单价" required>
          <el-input v-model="priceForm.rate_amount" placeholder="如 0.2500" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="priceDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="doPrice">保存</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { reportApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const canReview = computed(() => auth.can('report_review'))
const canManageWage = computed(() => auth.can('wage_manage'))

const rows = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20, status: undefined as string | undefined })

const reviewDialog = ref(false)
const priceDialog = ref(false)
const saving = ref(false)
const current = ref<any>(null)
const reviewForm = reactive<any>({ qty_ok: 0, qty_rework: 0, qty_scrap: 0, remark: '' })
const priceForm = reactive<any>({ rate_amount: '' })

function fmtDateTime(v?: string) {
  return v ? v.replace('T', ' ').slice(0, 19) : '—'
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await reportApi.list(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

function openReview(row: any) {
  current.value = row
  Object.assign(reviewForm, { qty_ok: row.qty, qty_rework: 0, qty_scrap: 0, remark: '' })
  reviewDialog.value = true
}

async function doReview() {
  const sum = (reviewForm.qty_ok || 0) + (reviewForm.qty_rework || 0) + (reviewForm.qty_scrap || 0)
  if (sum !== current.value.qty) {
    ElMessage.warning('合格、返修、报废之和必须等于报工数量')
    return
  }
  saving.value = true
  try {
    await reportApi.review(current.value.id, {
      qty_ok: reviewForm.qty_ok,
      qty_rework: reviewForm.qty_rework,
      qty_scrap: reviewForm.qty_scrap,
      remark: reviewForm.remark,
    })
    ElMessage.success('已审核')
    reviewDialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

function openPrice(row: any) {
  current.value = row
  priceForm.rate_amount = ''
  priceDialog.value = true
}

async function doPrice() {
  if (!priceForm.rate_amount?.trim()) {
    ElMessage.warning('请填写单价')
    return
  }
  saving.value = true
  try {
    await reportApi.setPrice(current.value.id, priceForm.rate_amount.trim())
    ElMessage.success('已设置单价')
    priceDialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

load(1)
</script>

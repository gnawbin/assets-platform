/**
 * 流程管理 API 服务
 *
 * 封装所有与流程管理相关的 Tauri 命令调用。
 * 包括：领用、归还、调拨、维修、报废、采购。
 */

import { api } from '@/utils/api';

// ======================== 类型定义 ========================

export interface AssetReceive {
    id: string;
    receive_no: string;
    asset_id: string;
    /** 资产名称（后端 LEFT JOIN 带出，缺失为空串） */
    asset_name: string;
    user_id: string;
    /** 领用人姓名（后端 LEFT JOIN 带出，缺失为空串） */
    user_name: string;
    department_id: string;
    /** 领用部门名称（后端 LEFT JOIN 带出，缺失为空串） */
    department_name: string;
    receive_date: string;
    reason: string;
    status: number;
    approve_by: string | null;
    approve_time: string | null;
    approve_remark: string | null;
    created_by: string | null;
    created_at: string | null;
    updated_by: string | null;
    updated_at: string | null;
}

export interface AssetReceiveInput {
    [key: string]: unknown;
    asset_id: string;
    user_id: string;
    department_id: string;
    receive_date: string;
    reason: string;
    status?: number;
}

export interface AssetReturn {
    id: string;
    return_no: string;
    /** 关联领用单 ID（后端自动匹配，未匹配到为 "0"） */
    receive_id: string;
    /** 领用编号（后端 LEFT JOIN 带出，缺失为空串） */
    receive_no: string;
    asset_id: string;
    /** 资产名称（后端 LEFT JOIN 带出，缺失为空串） */
    asset_name: string;
    user_id: string;
    /** 归还人姓名（后端 LEFT JOIN 带出，缺失为空串） */
    user_name: string;
    return_date: string;
    asset_status: number;
    remark: string | null;
    confirm_by: string;
    confirm_time: string;
    created_by: string | null;
    created_at: string | null;
    updated_by: string | null;
    updated_at: string | null;
}

export interface AssetReturnInput {
    [key: string]: unknown;
    /** 不传时后端按「同资产 + 同归还人」自动匹配最近一条领用单 */
    receive_id?: string;
    asset_id: string;
    user_id: string;
    return_date: string;
    asset_status?: number;
    remark?: string;
    confirm_by: string;
    confirm_time: string;
}

export interface AssetTransfer {
    id: string;
    transfer_no: string;
    asset_id: string;
    /** 资产名称（后端 LEFT JOIN 带出，缺失为空串） */
    asset_name: string;
    out_dept_id: string;
    /** 调出部门名称（后端 LEFT JOIN 带出，缺失为空串） */
    out_dept_name: string;
    in_dept_id: string;
    /** 调入部门名称（后端 LEFT JOIN 带出，缺失为空串） */
    in_dept_name: string;
    out_user_id: string;
    /** 调出人姓名（后端 LEFT JOIN 带出，缺失为空串） */
    out_user_name: string;
    in_user_id: string;
    /** 调入人姓名（后端 LEFT JOIN 带出，缺失为空串） */
    in_user_name: string;
    transfer_date: string;
    reason: string;
    status: number;
    approve_by: string | null;
    approve_time: string | null;
    created_by: string | null;
    created_at: string | null;
    updated_by: string | null;
    updated_at: string | null;
}

export interface AssetTransferInput {
    [key: string]: unknown;
    asset_id: string;
    out_dept_id: string;
    in_dept_id: string;
    out_user_id: string;
    in_user_id: string;
    transfer_date: string;
    reason: string;
    status?: number;
}

export interface AssetRepair {
    id: string;
    repair_no: string;
    asset_id: string;
    /** 资产名称（后端 LEFT JOIN 带出，缺失为空串） */
    asset_name: string;
    fault_desc: string;
    repair_desc: string | null;
    repair_user_id: string | null;
    /** 维修人姓名（后端 LEFT JOIN 带出，缺失为空串） */
    repair_user_name: string;
    repair_dept_id: string | null;
    /** 维修部门名称（后端 LEFT JOIN 带出，缺失为空串） */
    repair_dept_name: string;
    repair_file_url: string | null;
    repair_type: number;
    vendor: string | null;
    cost: number | null;
    apply_date: string;
    repair_date: string | null;
    finish_date: string | null;
    status: number;
    created_by: string | null;
    created_at: string | null;
    updated_by: string | null;
    updated_at: string | null;
}

export interface AssetRepairInput {
    [key: string]: unknown;
    asset_id: string;
    fault_desc: string;
    repair_desc?: string;
    repair_user_id?: string;
    repair_dept_id?: string;
    repair_file_url?: string;
    repair_type?: number;
    vendor?: string;
    cost?: number;
    apply_date: string;
    repair_date?: string;
    finish_date?: string;
    status?: number;
}

export interface AssetScrap {
    id: string;
    scrap_no: string;
    asset_id: string;
    /** 资产名称（后端 LEFT JOIN 带出，缺失为空串） */
    asset_name: string;
    reason: string;
    scrap_date: string;
    status: number;
    approve_by: string | null;
    approve_time: string | null;
    handle_user: string | null;
    /** 处理人姓名（后端 LEFT JOIN 带出，缺失为空串） */
    handle_user_name: string;
    created_by: string | null;
    created_at: string | null;
    updated_by: string | null;
    updated_at: string | null;
}

export interface AssetScrapInput {
    [key: string]: unknown;
    asset_id: string;
    reason: string;
    scrap_date: string;
    status?: number;
    handle_user?: string;
}

export interface AssetPurchase {
    id: string;
    purchase_no: string;
    asset_name: string;
    category_id: string;
    /** 分类名称（后端 LEFT JOIN 带出，缺失为空串） */
    category_name: string;
    model: string | null;
    manufacturer: string | null;
    quantity: number;
    unit_price: number | null;
    total_price: number | null;
    apply_user: string;
    /** 申请人姓名（后端 LEFT JOIN 带出，缺失为空串） */
    apply_user_name: string;
    dept_id: string;
    /** 申请部门名称（后端 LEFT JOIN 带出，缺失为空串） */
    dept_name: string;
    reason: string;
    status: number;
    supplier: string | null;
    purchase_date: string | null;
    arrive_date: string | null;
    created_by: string | null;
    created_at: string | null;
    updated_by: string | null;
    updated_at: string | null;
}

export interface AssetPurchaseInput {
    [key: string]: unknown;
    asset_name: string;
    category_id: string;
    model?: string;
    manufacturer?: string;
    quantity: number;
    unit_price?: number;
    total_price?: number;
    apply_user: string;
    dept_id: string;
    reason: string;
    status?: number;
    supplier?: string;
    purchase_date?: string;
    arrive_date?: string;
}

// ======================== 领用管理 ========================

/** 获取所有领用记录 */
export function getReceives() {
    return api.get<AssetReceive[]>('get_receives');
}

/** 新增领用记录 */
export function insertReceive(params: AssetReceiveInput) {
    return api.post<AssetReceive>('insert_receive', params);
}

/** 更新领用记录 */
export function updateReceive(id: string, params: AssetReceiveInput) {
    return api.put<AssetReceive>('update_receive', { ...params, id });
}

/** 删除领用记录 */
export function deleteReceive(id: string) {
    return api.delete<null>('delete_receive', { id });
}

// ======================== 归还管理 ========================

/** 获取所有归还记录 */
export function getReturns() {
    return api.get<AssetReturn[]>('get_returns');
}

/** 新增归还记录 */
export function insertReturn(params: AssetReturnInput) {
    return api.post<AssetReturn>('insert_return', params);
}

/** 更新归还记录 */
export function updateReturn(id: string, params: AssetReturnInput) {
    return api.put<AssetReturn>('update_return', { ...params, id });
}

/** 删除归还记录 */
export function deleteReturn(id: string) {
    return api.delete<null>('delete_return', { id });
}

// ======================== 调拨管理 ========================

/** 获取所有调拨记录 */
export function getTransfers() {
    return api.get<AssetTransfer[]>('get_transfers');
}

/** 新增调拨记录 */
export function insertTransfer(params: AssetTransferInput) {
    return api.post<AssetTransfer>('insert_transfer', params);
}

/** 更新调拨记录 */
export function updateTransfer(id: string, params: AssetTransferInput) {
    return api.put<AssetTransfer>('update_transfer', { ...params, id });
}

/** 删除调拨记录 */
export function deleteTransfer(id: string) {
    return api.delete<null>('delete_transfer', { id });
}

// ======================== 维修管理 ========================

/** 获取所有维修记录 */
export function getRepairs() {
    return api.get<AssetRepair[]>('get_repairs');
}

/** 新增维修记录 */
export function insertRepair(params: AssetRepairInput) {
    return api.post<AssetRepair>('insert_repair', params);
}

/** 更新维修记录 */
export function updateRepair(id: string, params: AssetRepairInput) {
    return api.put<AssetRepair>('update_repair', { ...params, id });
}

/** 删除维修记录 */
export function deleteRepair(id: string) {
    return api.delete<null>('delete_repair', { id });
}

// ======================== 报废管理 ========================

/** 获取所有报废记录 */
export function getScraps() {
    return api.get<AssetScrap[]>('get_scraps');
}

/** 新增报废记录 */
export function insertScrap(params: AssetScrapInput) {
    return api.post<AssetScrap>('insert_scrap', params);
}

/** 更新报废记录 */
export function updateScrap(id: string, params: AssetScrapInput) {
    return api.put<AssetScrap>('update_scrap', { ...params, id });
}

/** 删除报废记录 */
export function deleteScrap(id: string) {
    return api.delete<null>('delete_scrap', { id });
}

// ======================== 采购管理 ========================

/** 获取所有采购记录 */
export function getPurchases() {
    return api.get<AssetPurchase[]>('get_purchases');
}

/** 新增采购记录 */
export function insertPurchase(params: AssetPurchaseInput) {
    return api.post<AssetPurchase>('insert_purchase', params);
}

/** 更新采购记录 */
export function updatePurchase(id: string, params: AssetPurchaseInput) {
    return api.put<AssetPurchase>('update_purchase', { ...params, id });
}

/** 删除采购记录 */
export function deletePurchase(id: string) {
    return api.delete<null>('delete_purchase', { id });
}

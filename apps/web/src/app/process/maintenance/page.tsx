import { redirect } from 'next/navigation';

/**
 * 「维修流程」旧路由（原为「页面建设中」占位页）。
 *
 * 侧边栏菜单与 /process 总览卡片统一指向已实现的维修管理页 `/process/repair`，
 * 这里仅做服务端重定向，兜住旧书签、外部链接以及数据库菜单尚未迁移时的旧 path。
 */
export default function ProcessMaintenancePage() {
    redirect('/process/repair');
}


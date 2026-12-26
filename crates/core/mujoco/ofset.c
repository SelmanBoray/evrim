/* mjModel ve mjData alanlarının bayt konumlarını Rust sabiti olarak basar (bkz. BENIOKU.md). */
#include <stddef.h>
#include <stdio.h>
#include <mujoco/mujoco.h>
#define M(f) printf("pub const M_%s: usize = %zu;\n", #f, offsetof(mjModel, f));
#define D(f) printf("pub const D_%s: usize = %zu;\n", #f, offsetof(mjData, f));
#define C(f) printf("pub const C_%s: usize = %zu;\n", #f, offsetof(mjContact, f));
int main(void) {
  printf("// mujoco/ofset.c üretti; elle değiştirme.\n#![allow(non_upper_case_globals, dead_code)]\npub const VERSION: i32 = %d;\n", mjVERSION_HEADER);
  M(nq) M(nv) M(nu) M(nbody) M(njnt) M(ngeom) M(nsite) M(nkey) M(nexclude) M(nhfield) M(nhfielddata)
  printf("pub const M_timestep: usize = %zu;\n", offsetof(mjModel, opt) + offsetof(mjOption, timestep));
  printf("pub const M_integrator: usize = %zu;\n", offsetof(mjModel, opt) + offsetof(mjOption, integrator));
  printf("pub const M_cone: usize = %zu;\n", offsetof(mjModel, opt) + offsetof(mjOption, cone));
  printf("pub const M_solver: usize = %zu;\n", offsetof(mjModel, opt) + offsetof(mjOption, solver));
  printf("pub const M_iterations: usize = %zu;\n", offsetof(mjModel, opt) + offsetof(mjOption, iterations));
  printf("pub const M_ls_iterations: usize = %zu;\n", offsetof(mjModel, opt) + offsetof(mjOption, ls_iterations));
  printf("pub const M_disableflags: usize = %zu;\n", offsetof(mjModel, opt) + offsetof(mjOption, disableflags));
  printf("pub const M_enableflags: usize = %zu;\n", offsetof(mjModel, opt) + offsetof(mjOption, enableflags));
  M(qpos0) M(body_parentid) M(body_weldid) M(body_jntnum) M(body_jntadr) M(body_pos) M(body_quat) M(body_mass) M(body_inertia) M(body_subtreemass)
  M(jnt_type) M(jnt_qposadr) M(jnt_dofadr) M(jnt_bodyid) M(jnt_limited) M(jnt_axis) M(jnt_range) M(jnt_actfrclimited) M(jnt_actfrcrange)
  M(geom_type) M(geom_contype) M(geom_conaffinity) M(geom_bodyid) M(geom_group) M(geom_size) M(geom_pos) M(geom_quat)
  M(site_bodyid) M(site_type) M(site_size) M(site_pos)
  M(actuator_trntype) M(actuator_trnid) M(actuator_ctrllimited) M(actuator_ctrlrange) M(actuator_forcelimited) M(actuator_forcerange)
  M(actuator_gainprm) M(actuator_biasprm) M(actuator_gear) M(key_qpos) M(key_ctrl) M(nsensor) M(nsensordata) M(sensor_type) M(sensor_objid) M(sensor_adr) M(ntext) M(text_adr) M(text_size) M(text_data) M(hfield_data)
  D(narena) D(maxuse_arena) D(ncon) D(nefc) D(warning) D(time) D(qpos) D(qvel) D(act) D(qacc_warmstart) D(ctrl) D(qfrc_applied) D(xfrc_applied)
  D(xpos) D(xquat) D(xipos) D(geom_xpos) D(site_xpos) D(subtree_com) D(sensordata) D(cvel) D(actuator_force) D(qfrc_actuator) D(contact)
  C(dist) C(pos) C(frame) C(geom) C(exclude) C(efc_address)
  printf("pub const CONTACT_SIZE: usize = %zu;\n", sizeof(mjContact));
  return 0;
}

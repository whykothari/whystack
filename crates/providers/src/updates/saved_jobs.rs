use super::*;
use rusqlite::{Connection, params};

pub const STILL_RUNNING: &str = "whystack-ui restarted during this update. The installer still runs, so this lane waits for it.";
pub const CONFIRM_FIRST: &str =
    "An earlier update in this lane was cut short. Confirm that its installer stopped first.";

#[cfg(not(test))]
pub fn db() -> Option<Connection> {
    whystack_base::database::open().ok()
}

#[cfg(test)]
pub fn db() -> Option<Connection> {
    None
}

#[cfg(not(test))]
pub fn old_file() -> Option<PathBuf> {
    whystack_base::whystack_folders::state_dir()
        .ok()
        .map(|d| d.join(format!("update-jobs-{}.json", whystack_base::page_settings::port())))
}

#[cfg(test)]
pub fn old_file() -> Option<PathBuf> {
    None
}

pub const START_SLACK: u64 = 5;

pub fn elapsed_secs(etime: &str) -> Option<u64> {
    let (days, clock) = etime.trim().split_once('-').map_or((Ok(0), etime.trim()), |(d, c)| (d.parse::<u64>(), c));
    let mut secs = 0;
    for part in clock.split(':') {
        secs = secs * 60 + part.parse::<u64>().ok()?;
    }
    Some(days.ok()? * 86_400 + secs)
}

pub fn leader_started(pid: u32) -> Option<u64> {
    let out = run_program::run(Spec::new("/bin/ps").args(["-o", "etime=", "-p", &pid.to_string()])).ok()?;
    let elapsed = out.ok.then(|| elapsed_secs(&out.all())).flatten()?;
    Some((now_ms() / 1000).saturating_sub(elapsed))
}

pub fn same_start(leader: Option<u64>, spawned_ms: Option<u64>) -> bool {
    match (leader, spawned_ms) {
        (Some(s), Some(at)) => s.abs_diff(at / 1000) <= START_SLACK,
        _ => true,
    }
}

pub fn group_alive(pgid: u32, spawned_ms: Option<u64>) -> bool {
    run_program::run(Spec::new("/bin/kill").args(["-0", "--", &format!("-{pgid}")])).is_ok_and(|o| o.ok)
        && same_start(spawned_ms.and_then(|_| leader_started(pgid)), spawned_ms)
}

pub fn stored_state(job: &Job) -> &'static str {
    if job.confirm {
        "unconfirmed"
    } else {
        job.state
    }
}

pub fn write(db: &Connection, list: &[Job]) -> Result<(), String> {
    let port = whystack_base::page_settings::port();
    let tx = db.unchecked_transaction().map_err(whystack_base::database::err)?;
    tx.execute("DELETE FROM update_jobs WHERE port = ?1", params![port])
        .map_err(whystack_base::database::err)?;
    for (seq, j) in list.iter().enumerate() {
        tx.execute(
            "INSERT INTO update_jobs (port, id, name, lane, state, output, started, pgid, seq, spawned)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                port,
                j.id,
                j.name,
                j.lane,
                stored_state(j),
                j.output,
                j.started as i64,
                j.pgid,
                seq as i64,
                j.spawned.map(|s| s as i64)
            ],
        )
        .map_err(whystack_base::database::err)?;
    }
    tx.commit().map_err(whystack_base::database::err)
}

pub fn save(list: &[Job]) {
    if let Some(db) = db()
        && let Err(e) = write(&db, list)
    {
        eprintln!("whystack-ui: {e}");
    }
}

pub fn revive(
    id: String,
    name: String,
    lane: String,
    state: &str,
    output: String,
    started: u64,
    group: Option<(u32, Option<u64>)>,
) -> Job {
    let pgid = group.map(|g| g.0);
    let spawned = group.and_then(|g| g.1);
    let mut job = Job {
        id,
        name,
        lane,
        state: "failed",
        output,
        started,
        pgid,
        spawned,
        confirm: false,
        orphan: false,
    };
    match (state, pgid) {
        ("done", _) => job.state = "done",
        ("failed", _) => {}
        ("cancelled", _) => job.state = "cancelled",
        ("queued", _) => job.output = NOT_STARTED.to_string(),
        ("running", Some(group)) if group_alive(group, spawned) => {
            job.state = "running";
            job.orphan = true;
            job.output = STILL_RUNNING.to_string();
        }
        ("running", Some(_)) => job.output = CUT_SHORT.to_string(),
        _ => {
            job.output = CUT_SHORT.to_string();
            job.confirm = true;
        }
    }
    job
}

pub fn read(db: &Connection) -> Vec<Job> {
    let Ok(mut rows) = db.prepare(
        "SELECT id, name, lane, state, output, started, pgid, spawned FROM update_jobs WHERE port = ?1 ORDER BY seq",
    ) else {
        return Vec::new();
    };
    rows.query_map(params![whystack_base::page_settings::port()], |r| {
        Ok(revive(
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            &r.get::<_, String>(3)?,
            r.get(4)?,
            r.get::<_, i64>(5)?.max(0) as u64,
            r.get::<_, Option<u32>>(6)?.map(|g| (g, r.get::<_, Option<i64>>(7).ok().flatten().map(|s| s.max(0) as u64))),
        ))
    })
    .map(|it| it.filter_map(Result::ok).collect())
    .unwrap_or_default()
}

pub fn load_saved() -> Vec<Job> {
    let Some(db) = db() else {
        return Vec::new();
    };
    if let Some(file) = old_file().filter(|f| fs::symlink_metadata(f).is_ok_and(|m| m.is_file())) {
        let old = fs::read_to_string(&file)
            .map(|t| read_jobs(&t))
            .unwrap_or_default();
        if write(&db, &old).is_ok() {
            let _ = fs::remove_file(&file);
        }
    }
    read(&db)
}

pub fn set_group(id: &str, pgid: u32) {
    let mut list = job_list();
    if let Some(job) = list.iter_mut().find(|j| j.id == id) {
        job.pgid = Some(pgid);
        job.spawned = Some(now_ms());
    }
    save(&list);
}

pub fn settle_orphans() -> Vec<String> {
    let mut list = job_list();
    let mut freed = Vec::new();
    for job in list.iter_mut().filter(|j| j.orphan && j.state == "running") {
        if !job.pgid.is_some_and(|g| group_alive(g, job.spawned)) {
            job.state = "failed";
            job.output = CUT_SHORT.to_string();
            job.orphan = false;
            freed.push(job.lane.clone());
        }
    }
    if !freed.is_empty() {
        save(&list);
    }
    freed
}

pub fn confirm_json(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = value["id"].as_str().ok_or("id is missing")?;
    let lane = {
        let mut list = job_list();
        let job = list
            .iter_mut()
            .find(|j| j.id == id && j.confirm)
            .ok_or_else(|| format!("No cut-short update for {id}."))?;
        job.confirm = false;
        let lane = job.lane.clone();
        save(&list);
        lane
    };
    next(&lane);
    Ok(json!({ "ok": true }).to_string())
}

pub fn run_job(id: &str, spec: &mut Spec) -> Result<(bool, String), String> {
    let out = run_program::run_watched(spec.limit(UPDATE_LIMIT).with_stderr(), &|pid| {
        set_group(id, pid)
    })?;
    Ok((out.ok, out.all()))
}

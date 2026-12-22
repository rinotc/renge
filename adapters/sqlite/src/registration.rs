use async_trait::async_trait;
use domains_event::repositories::{Applicant, RegistrationRepository};
use domains_event::schedule::Event;
use laravel::db;

pub struct SqliteRegistrations;

#[async_trait]
impl RegistrationRepository for SqliteRegistrations {
    type Error = laravel::Error;
    async fn attendance(&self, event: &Event, uid: u64) -> laravel::Result<Option<String>> {
        let org = event.org;
        let id = &event.id;
        db::query!("SELECT attendance FROM participants p JOIN applications a ON a.org=p.org AND a.event=p.event AND a.person=p.id WHERE a.org={org} AND a.event={id} AND a.uid={uid}").scalar::<String>().await
    }

    async fn save(
        &self,
        event: &Event,
        applicant: Applicant<'_>,
        attendance: &str,
    ) -> laravel::Result<()> {
        let org = event.org;
        let id = &event.id;
        let uid = applicant.uid;
        let person = db::query!(
            "SELECT person FROM applications WHERE org={org} AND event={id} AND uid={uid}"
        )
        .scalar::<String>()
        .await?;
        if let Some(key) = person {
            db::query!("UPDATE participants SET attendance={attendance} WHERE org={org} AND event={id} AND id={key}").update().await?;
        } else {
            let key = uuid::Uuid::new_v4().to_string();
            let name = applicant.name;
            let email = applicant.email;
            db::query!("INSERT INTO participants(org,event,id,name,email,attendance) VALUES({org},{id},{key},{name},{email},{attendance})").insert().await?;
            db::query!("INSERT INTO applications VALUES({org},{id},{uid},{key})")
                .insert()
                .await?;
        }

        Ok(())
    }
    async fn record_reminders(
        &self,
        event: &Event,
        day: chrono::NaiveDate,
        message: &str,
    ) -> laravel::Result<()> {
        let org = event.org;
        let id = &event.id;
        let today = day.to_string();
        db::query!("INSERT INTO reminders(org,event,person,day,recipient,message) SELECT org,event,id,{today},'test-only',{message} FROM participants WHERE org={org} AND event={id} AND attendance='pending' ON CONFLICT(org,event,person,day) DO NOTHING").insert().await?;
        Ok(())
    }
}

#[derive(db::FromRow)]
struct Answer {
    event: String,
    attendance: String,
}

pub async fn answers(
    org: i64,
    uid: u64,
    year: i32,
) -> laravel::Result<std::collections::HashMap<String, String>> {
    let rows = db::query!(
        "SELECT a.event,p.attendance FROM applications a
        JOIN participants p ON p.org=a.org AND p.event=a.event AND p.id=a.person
        JOIN events e ON e.org=a.org AND e.id=a.event
        WHERE a.org={org} AND a.uid={uid} AND e.year={year}"
    )
    .select_as::<Answer>()
    .await?;
    Ok(rows.into_iter().map(|a| (a.event, a.attendance)).collect())
}

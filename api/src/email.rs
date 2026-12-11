use std::sync::Mutex;

#[derive(Clone, Debug)]
pub struct Mail {
    pub to: String,
    pub subject: &'static str,
    pub body: String,
}

/// Development only for now: prints emails to the log and keeps the latest ones for the tests.
#[derive(Default)]
pub struct Mailer(Mutex<Vec<Mail>>);

impl Mailer {
    pub fn send(&self, mail: Mail) {
        tracing::info!("email to {}: {}\n\n{}\n", mail.to, mail.subject, mail.body);
        let mut sent = self.0.lock().unwrap();
        if sent.len() == 50 {
            sent.remove(0);
        }
        sent.push(mail);
    }

    pub fn sent(&self) -> Vec<Mail> {
        self.0.lock().unwrap().clone()
    }
}

import type { ReactNode } from "react";
import { Link } from "react-router";
import { LEGAL } from "../site";

/** Shows a detail from site.ts. A blank, or a placeholder, is highlighted. */
function Fill({ value, what, placeholder = false }: { value: string; what: string; placeholder?: boolean }) {
  if (!value) return <mark>[{what}]</mark>;
  return placeholder ? <mark title="Placeholder">{value}</mark> : <>{value}</>;
}
const isPlaceholder = (key: string) => LEGAL.placeholders.includes(key);
const operator = <Fill value={LEGAL.operator} what="who runs Charmed" placeholder={isPlaceholder("operator")} />;
const contact = LEGAL.contact ? (
  isPlaceholder("contact") ? <mark title="Placeholder">{LEGAL.contact}</mark> : <a href={`mailto:${LEGAL.contact}`}>{LEGAL.contact}</a>
) : (
  <Fill value="" what="contact email" />
);

function Page({ title, children }: { title: string; children: ReactNode }) {
  return (
    <main className="wrap legal">
      <title>{`${title} | Charmed`}</title>
      <h1>{title}</h1>
      {LEGAL.draft && (
        <p className="hint" role="note">
          Draft. The highlighted details are placeholders or still to be filled in before Charmed opens to everyone.
        </p>
      )}
      <p className="small">Last updated: <Fill value={LEGAL.updated} what="date" /></p>
      {children}
    </main>
  );
}

export function Terms() {
  return (
    <Page title="Terms of use">
      <p className="lead">
        These terms are the agreement between you and {operator}, who runs Charmed. By creating an account you agree to
        them and to our <Link to="/privacy">privacy policy</Link>. We've kept them as plain as we can.
      </p>

      <h2>Who can join</h2>
      <ul>
        <li>You're at least 18 years old.</li>
        <li>You live in the United States.</li>
        <li>You're a real person, and this is your only account.</li>
        <li>The law doesn't stop you from using a site like this.</li>
        <li>You haven't been convicted of a violent or sexual crime, and you aren't required to register as a sex offender.</li>
      </ul>

      <h2>Your account</h2>
      <p>
        Keep your password to yourself. You're responsible for what happens in your account. If you think someone else
        has used it, change your password on the <Link to="/account">Account</Link> page, which also logs out every other
        device.
      </p>

      <h2>How to treat people</h2>
      <p>Charmed works when people are honest and kind. So:</p>
      <ul>
        <li>Be yourself: your own photos, your real first name and your real age.</li>
        <li>No harassment, threats, hate or slurs. Some words are blocked outright.</li>
        <li>No nudity or sexual photos, and nothing sexual in your profile.</li>
        <li>Never share someone's intimate photos or private information without their permission.</li>
        <li>No asking for money, selling, advertising, recruiting or scams.</li>
        <li>Don't pretend to be someone else.</li>
        <li>Don't copy people's profiles, use bots or scripts, or try to get around limits, blocks or suspensions.</li>
        <li>Don't use Charmed for business.</li>
      </ul>

      <h2>Messages</h2>
      <p>
        Anyone can write to anyone. Your first message goes to the other person's Requests, and you can send up to three
        before they reply. You can start up to 15 new conversations a day. Anyone can decline a request or block you,
        and you can do the same.
      </p>

      <h2>What you post</h2>
      <p>
        What you post stays yours. You give us permission to store it, resize your photos, and show it to other members,
        only to run Charmed. That permission ends when you delete it or your account, except for copies in backups
        (see the <Link to="/privacy">privacy policy</Link>) and what's needed to handle a report.
      </p>

      <h2>When we step in</h2>
      <p>
        We review reports and may remove photos or text, or suspend accounts, that break these terms or put people at
        risk. We may do that without warning when someone's safety is at stake. We can't check everything, so please
        report what worries you. The person you report never finds out who reported them.
      </p>

      <h2>Your safety</h2>
      <p>
        We don't run background checks and we don't verify who members are. Take care when you meet people, and read
        our <Link to="/safety">safety tips</Link>. We aren't responsible for how members behave, on Charmed or off it.
      </p>

      <h2>The service</h2>
      <p>
        Charmed is free. We provide it as it is and as available, and we may change it or stop it. To the extent the law
        allows, we aren't liable for indirect or consequential losses, or for anything members do, and our total
        liability to you is limited to $100.
      </p>

      <h2>Leaving, or being asked to leave</h2>
      <p>
        You can delete your account at any time on the <Link to="/account">Account</Link> page. We may suspend or close
        accounts that break these terms.
      </p>

      <h2>Disagreements</h2>
      <p>
        If something goes wrong, write to us at {contact} first: most problems can be fixed that way. These terms are
        governed by the laws of <Fill value={LEGAL.state} what="state" />.
      </p>

      <h2>Changes</h2>
      <p>
        If we change these terms in a way that matters, we'll update the date at the top and tell members by email
        before the change takes effect. Questions: {contact}.
      </p>
    </Page>
  );
}

export function Privacy() {
  return (
    <Page title="Privacy policy">
      <p className="lead">
        This explains what Charmed keeps about you, who sees it, and how to get it deleted. Charmed is run by {operator}.
        Write to {contact} with any question.
      </p>
      <p><b>The short version:</b> we keep what you give us to run the site. No ads, no selling your information, no tracking.</p>

      <h2>What you give us</h2>
      <ul>
        <li><b>Your account:</b> email address, password, birthday and settings such as Appearance. We store your password only as a scrambled hash,
          so nobody can read it, including us.</li>
        <li><b>Your profile:</b> first name, gender, city, bio, what you're looking for, who you're interested in,
          platforms, pets, kids, drinking, your shelf of favorites, hobbies and sports, and your profile theme.</li>
        <li><b>Photos:</b> up to six.</li>
        <li><b>Messages</b> you send and receive, and the people you block or report.</li>
      </ul>

      <h2>What we collect on our own</h2>
      <ul>
        <li><b>One cookie</b>, to keep you logged in. There are no advertising or analytics cookies, and no
          trackers.</li>
        <li><b>Your IP address</b>, briefly, to slow down anyone guessing passwords or creating many accounts. It's kept in
          memory for at most a day and isn't saved with your account.</li>
        <li><b>Server logs</b> of requests, such as which page was asked for and when, to keep the site running. They
          don't include messages.</li>
      </ul>

      <h2>What other members see</h2>
      <p>
        Members see your profile and photos: your first name, age and everything else you add. Visitors who aren't
        members see nothing.
      </p>
      <ul>
        <li><b>Never shown to anyone:</b> your email address, your birthday (only your age shows), and who you're
          interested in.</li>
        <li><b>Your location:</b> we never ask where you are. Members see the city you picked and roughly how far it is from
          theirs.</li>
        <li><b>Sensitive details:</b> your gender and who you're interested in can say something about your sexual
          orientation. We use "interested in" only to choose who search shows you first.</li>
        <li><b>Photos:</b> when you upload a photo we save a new copy of it, which drops hidden details such as where it was
          taken. Anyone who has a photo's web address can open it. Those addresses are long and random, and we only show
          them to members.</li>
      </ul>

      <h2>Messages</h2>
      <p>
        Messages are stored on our servers so they can be delivered. They are not end-to-end encrypted. We don't read
        them, with one exception: when someone reports a person, an admin reviewing the report can see the messages that
        person sent to whoever reported them, and nothing else of their messages.
      </p>

      <h2>How we use it</h2>
      <p>
        To run Charmed: show your profile, search, deliver messages, send you account emails (such as confirming your
        address or resetting your password), email you when someone writes while you're away (you can turn that off on
        the <Link to="/account">Account</Link> page; those emails say who wrote, never what), and keep people safe with limits, reports and a filter for slurs. We
        don't use your information for advertising, we don't sell it, and we don't share it for others' marketing.
      </p>

      <h2>Who else handles it</h2>
      <p>These companies store or carry information for us, under contract, only to run Charmed:</p>
      <ul>
        <li><b>Vultr</b> hosts the site, its database and your photos, and keeps backups of them.</li>
        <li><b>Cloudflare</b> looks up our web address, and passes on what you write to {contact}. From there it goes to our
          email inbox, with another provider.</li>
        <li><b>Resend</b> delivers our emails, so it sees your email address and what we send you.</li>
      </ul>
      <p>
        We also share information when the law requires it, or when we believe it's needed to protect someone from
        serious harm.
      </p>

      <h2>How long we keep it</h2>
      <ul>
        <li><b>While your account exists</b>, we keep what you've added until you change or delete it.</li>
        <li><b>When you delete your account</b>, your profile, photos and conversations (both sides) are removed from the
          site right away. Copies in our backups are overwritten within <Fill value={LEGAL.backupDays} what="number" /> days.</li>
        <li><b>Reports you made</b> stay without your name, so we can still act on them.</li>
        <li><b>Suspended accounts</b> are kept so the decision can be reviewed or undone.</li>
      </ul>

      <h2>Your choices</h2>
      <ul>
        <li><b>See and change</b> your information on your profile, the edit page and the <Link to="/account">Account</Link> page.</li>
        <li><b>Delete everything</b> on the <Link to="/account">Account</Link> page.</li>
        <li><b>Get a copy</b> of your information by writing to {contact}.</li>
      </ul>
      <p>
        Depending on your state, you may have more rights, such as knowing exactly what we hold. Write to {contact}
        and we'll answer within 45 days. We won't treat you differently for asking.
      </p>

      <h2>Adults only</h2>
      <p>Charmed is for people 18 and over. If we learn that someone is younger, we delete their account.</p>

      <h2>Keeping it safe</h2>
      <p>
        We hash passwords, use encrypted connections, and limit how often anyone can try to log in. No system is
        perfect: if your information is ever exposed, we'll tell you as the law requires.
      </p>

      <h2>Changes</h2>
      <p>If we change this policy in a way that matters, we'll update the date at the top and tell members by email first.</p>
    </Page>
  );
}

export function Safety() {
  return (
    <Page title="Safety">
      <p className="lead">
        Most people here are just looking for someone to play with, date or befriend. These habits help keep it that way.
        If you're in danger right now, call <a href="tel:911">911</a>.
      </p>

      <h2>Before you meet</h2>
      <ul>
        <li><b>Take your time.</b> Keep talking on Charmed until you're comfortable. If something goes wrong, you can still
          report it here.</li>
        <li><b>Video call first,</b> or play a game together online. Someone who keeps avoiding it may not be who they say.</li>
        <li><b>Keep personal details back</b> at first: your address, workplace, last name and money matters.</li>
      </ul>

      <h2>When you meet</h2>
      <ul>
        <li>Meet somewhere public and busy: a café, a game store, a board game bar.</li>
        <li>Tell a friend where you're going, when, and who with. Send them the person's profile.</li>
        <li>Get yourself there and back. Keep your phone charged.</li>
        <li>Watch your drink, and know your limits.</li>
        <li>You can leave at any time, for any reason.</li>
      </ul>

      <h2>Scams</h2>
      <p>Scammers use dating sites. Be careful when someone:</p>
      <ul>
        <li>asks for money, gift cards or cryptocurrency, for any reason, however good the story;</li>
        <li>offers investment tips, or a way to make money fast;</li>
        <li>wants to move to another app right away;</li>
        <li>can never video call, or is always overseas, in the military or on an oil rig;</li>
        <li>asks for a code you received by text or email. Never share those.</li>
      </ul>
      <p>
        Report them to us, and to the FTC at <a href="https://reportfraud.ftc.gov">ReportFraud.ftc.gov</a>. If you've lost
        money or someone is threatening you, report it to the FBI at <a href="https://www.ic3.gov">ic3.gov</a>.
      </p>

      <h2>Intimate photos</h2>
      <p>
        Never share anyone's intimate photos without their permission: it hurts people and in many states it's a crime.
        If someone shares or threatens to share yours, it isn't your fault. The Cyber Civil Rights Initiative helpline
        can help at <a href="tel:18448782274">1-844-878-2274</a>, and <a href="https://stopncii.org">StopNCII.org</a> can
        help stop images spreading on many websites.
      </p>

      <h2>Charmed's tools</h2>
      <ul>
        <li><b>Decline</b> a request you don't want. It disappears for you, and they can't write again.</li>
        <li><b>Block</b> anyone, from their profile (Report or block) or from a request. You'll no longer see each other
          anywhere on Charmed.</li>
        <li><b>Report</b> anyone, from their profile. An admin reviews every report. They never find out who reported
          them.</li>
      </ul>

      <h2>Get help</h2>
      <ul className="help">
        <li><b>Emergency:</b> call <a href="tel:911">911</a>.</li>
        <li><b>National Domestic Violence Hotline:</b> call <a href="tel:18007997233">1-800-799-7233</a>, or text START to
          88788. Free, confidential, all day and night.</li>
        <li><b>RAINN National Sexual Assault Hotline:</b> call <a href="tel:18006564673">1-800-656-4673</a>, or chat at{" "}
          <a href="https://rainn.org">rainn.org</a>.</li>
        <li><b>988 Suicide & Crisis Lifeline:</b> call or text <a href="tel:988">988</a>.</li>
        <li><b>Cyber Civil Rights Initiative</b>, for image abuse: <a href="tel:18448782274">1-844-878-2274</a>.</li>
      </ul>
      <p>Anything else: write to us at {contact}.</p>
    </Page>
  );
}

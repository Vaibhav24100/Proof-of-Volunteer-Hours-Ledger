#![no_std]
use soroban_sdk::{contract, contractimpl, contracttype, Address, Env, String, Vec};

// Data structures
#[contracttype]
#[derive(Clone)]
pub struct VolunteerRecord {
    pub volunteer: Address,
    pub organization: Address,
    pub hours: u32,
    pub timestamp: u64,
    pub activity_hash: String, // IPFS hash
    pub approved: bool,
}

#[contracttype]
#[derive(Clone)]
pub struct Badge {
    pub badge_id: u32,
    pub milestone: u32, // hours milestone
    pub issued_at: u64,
}

#[contracttype]
pub enum DataKey {
    // Organization whitelist
    Organization(Address),
    // Volunteer total hours
    VolunteerHours(Address),
    // Individual record
    Record(u64), // record_id
    // Record counter
    RecordCounter,
    // Volunteer badges
    VolunteerBadges(Address),
    // Admin
    Admin,
}

#[contract]
pub struct VolunteerHoursContract;

#[contractimpl]
impl VolunteerHoursContract {
    /// Initialize contract with admin
    pub fn initialize(env: Env, admin: Address) {
        if env.storage().instance().has(&DataKey::Admin) {
            panic!("Already initialized");
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::RecordCounter, &0u64);
    }

    /// Register an organization (admin only)
    pub fn register_organization(env: Env, admin: Address, org: Address) {
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("Unauthorized");
        }
        env.storage().persistent().set(&DataKey::Organization(org.clone()), &true);
    }

    /// Submit volunteer hours (volunteer initiates)
    pub fn submit_hours(
        env: Env,
        volunteer: Address,
        organization: Address,
        hours: u32,
        activity_hash: String,
    ) -> u64 {
        volunteer.require_auth();

        // Check if organization is registered
        let is_org: bool = env.storage()
            .persistent()
            .get(&DataKey::Organization(organization.clone()))
            .unwrap_or(false);
        
        if !is_org {
            panic!("Organization not registered");
        }

        // Get and increment record counter
        let record_id: u64 = env.storage()
            .instance()
            .get(&DataKey::RecordCounter)
            .unwrap_or(0);
        
        let new_record_id = record_id + 1;
        env.storage().instance().set(&DataKey::RecordCounter, &new_record_id);

        // Create record
        let record = VolunteerRecord {
            volunteer: volunteer.clone(),
            organization: organization.clone(),
            hours,
            timestamp: env.ledger().timestamp(),
            activity_hash,
            approved: false,
        };

        env.storage().persistent().set(&DataKey::Record(new_record_id), &record);
        
        new_record_id
    }

    /// Approve volunteer hours (organization only)
    pub fn approve_hours(env: Env, organization: Address, record_id: u64) {
        organization.require_auth();

        // Verify organization
        let is_org: bool = env.storage()
            .persistent()
            .get(&DataKey::Organization(organization.clone()))
            .unwrap_or(false);
        
        if !is_org {
            panic!("Unauthorized organization");
        }

        // Get record
        let mut record: VolunteerRecord = env.storage()
            .persistent()
            .get(&DataKey::Record(record_id))
            .unwrap();

        // Verify organization matches
        if record.organization != organization {
            panic!("Organization mismatch");
        }

        if record.approved {
            panic!("Already approved");
        }

        // Approve record
        record.approved = true;
        env.storage().persistent().set(&DataKey::Record(record_id), &record);

        // Update volunteer total hours
        let current_hours: u32 = env.storage()
            .persistent()
            .get(&DataKey::VolunteerHours(record.volunteer.clone()))
            .unwrap_or(0);
        
        let new_total = current_hours + record.hours;
        env.storage().persistent().set(
            &DataKey::VolunteerHours(record.volunteer.clone()),
            &new_total
        );

        // Check for badge milestones
        Self::check_and_mint_badges(env.clone(), record.volunteer.clone(), new_total);
    }

    /// Reject volunteer hours (organization only)
    pub fn reject_hours(env: Env, organization: Address, record_id: u64) {
        organization.require_auth();

        let is_org: bool = env.storage()
            .persistent()
            .get(&DataKey::Organization(organization.clone()))
            .unwrap_or(false);
        
        if !is_org {
            panic!("Unauthorized organization");
        }

        let record: VolunteerRecord = env.storage()
            .persistent()
            .get(&DataKey::Record(record_id))
            .unwrap();

        if record.organization != organization {
            panic!("Organization mismatch");
        }

        // Remove record
        env.storage().persistent().remove(&DataKey::Record(record_id));
    }

    /// Get volunteer total verified hours
    pub fn get_volunteer_hours(env: Env, volunteer: Address) -> u32 {
        env.storage()
            .persistent()
            .get(&DataKey::VolunteerHours(volunteer))
            .unwrap_or(0)
    }

    /// Get specific record
    pub fn get_record(env: Env, record_id: u64) -> VolunteerRecord {
        env.storage()
            .persistent()
            .get(&DataKey::Record(record_id))
            .unwrap()
    }

    /// Get volunteer badges
    pub fn get_badges(env: Env, volunteer: Address) -> Vec<Badge> {
        env.storage()
            .persistent()
            .get(&DataKey::VolunteerBadges(volunteer))
            .unwrap_or(Vec::new(&env))
    }

    /// Internal: Check and mint badges for milestones
    fn check_and_mint_badges(env: Env, volunteer: Address, total_hours: u32) {
        let milestones = [10u32, 50, 100, 250, 500, 1000];
        let mut badges: Vec<Badge> = env.storage()
            .persistent()
            .get(&DataKey::VolunteerBadges(volunteer.clone()))
            .unwrap_or(Vec::new(&env));

        for milestone in milestones.iter() {
            if total_hours >= *milestone {
                // Check if badge already exists
                let has_badge = badges.iter().any(|b| b.milestone == *milestone);
                
                if !has_badge {
                    let badge = Badge {
                        badge_id: badges.len() as u32,
                        milestone: *milestone,
                        issued_at: env.ledger().timestamp(),
                    };
                    badges.push_back(badge);
                }
            }
        }

        env.storage().persistent().set(&DataKey::VolunteerBadges(volunteer), &badges);
    }

    /// Check if address is registered organization
    pub fn is_organization(env: Env, address: Address) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::Organization(address))
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::{
        testutils::Address as _,
        Address, Env,
    };

    #[test]
    fn test_volunteer_workflow() {
        let env = Env::default();
        env.mock_all_auths(); // This is the key fix - mock all authentications
        
        let contract_id = env.register(VolunteerHoursContract, ());
        let client = VolunteerHoursContractClient::new(&env, &contract_id);

        let admin = Address::generate(&env);
        let org = Address::generate(&env);
        let volunteer = Address::generate(&env);

        // Initialize
        client.initialize(&admin);

        // Register organization
        client.register_organization(&admin, &org);

        // Verify organization is registered
        assert!(client.is_organization(&org));

        // Submit hours
        let activity_hash = String::from_str(&env, "QmTest123");
        let record_id = client.submit_hours(&volunteer, &org, &15, &activity_hash);
        assert_eq!(record_id, 1);

        // Check record before approval
        let record = client.get_record(&record_id);
        assert_eq!(record.hours, 15);
        assert_eq!(record.approved, false);

        // Approve hours
        client.approve_hours(&org, &record_id);

        // Verify record is approved
        let approved_record = client.get_record(&record_id);
        assert_eq!(approved_record.approved, true);

        // Verify total hours
        let total = client.get_volunteer_hours(&volunteer);
        assert_eq!(total, 15);

        // Check badges - should have 10-hour badge
        let badges = client.get_badges(&volunteer);
        assert_eq!(badges.len(), 1);
        assert_eq!(badges.get(0).unwrap().milestone, 10);
    }

    #[test]
    fn test_badge_milestones() {
        let env = Env::default();
        env.mock_all_auths();
        
        let contract_id = env.register(VolunteerHoursContract, ());
        let client = VolunteerHoursContractClient::new(&env, &contract_id);

        let admin = Address::generate(&env);
        let org = Address::generate(&env);
        let volunteer = Address::generate(&env);

        client.initialize(&admin);
        client.register_organization(&admin, &org);

        // Submit and approve 60 hours
        let activity_hash = String::from_str(&env, "QmTest456");
        let record_id = client.submit_hours(&volunteer, &org, &60, &activity_hash);
        client.approve_hours(&org, &record_id);

        // Should have 2 badges: 10 and 50 hour milestones
        let badges = client.get_badges(&volunteer);
        assert_eq!(badges.len(), 2);
        
        let total_hours = client.get_volunteer_hours(&volunteer);
        assert_eq!(total_hours, 60);
    }

    #[test]
    #[should_panic(expected = "Organization not registered")]
    fn test_submit_to_unregistered_org() {
        let env = Env::default();
        env.mock_all_auths();
        
        let contract_id = env.register(VolunteerHoursContract, ());
        let client = VolunteerHoursContractClient::new(&env, &contract_id);

        let admin = Address::generate(&env);
        let org = Address::generate(&env);
        let volunteer = Address::generate(&env);

        client.initialize(&admin);
        // Don't register org - should panic

        let activity_hash = String::from_str(&env, "QmTest789");
        client.submit_hours(&volunteer, &org, &10, &activity_hash);
    }

    #[test]
    #[should_panic(expected = "Already initialized")]
    fn test_double_initialization() {
        let env = Env::default();
        env.mock_all_auths();
        
        let contract_id = env.register(VolunteerHoursContract, ());
        let client = VolunteerHoursContractClient::new(&env, &contract_id);

        let admin1 = Address::generate(&env);
        let admin2 = Address::generate(&env);

        client.initialize(&admin1);
        client.initialize(&admin2); // Should panic
    }
}
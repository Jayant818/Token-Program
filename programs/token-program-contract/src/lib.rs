use anchor_lang::{prelude::{*}};

use crate::program::TokenProgramContract;

declare_id!("24DpaB2iB1gZFM5mUJ9Wyb79xiCcpiVcRbSrqkvX5Coo");

#[program]
pub mod token_program_contract {

    use super::*;

    pub fn initialize_mint(ctx:Context<InitializeMint>, mint_authority: Pubkey, decimals: u8, freeze_authority: Option<Pubkey>,name:String)->Result<()>{

        require!(name.len()<=50, TokenProgramError::NameTooLong);

        let mint_account = &mut ctx.accounts.mint_account;

        mint_account.decimals = decimals;
        mint_account.mint_authority = mint_authority;
        mint_account.freeze_authority = freeze_authority;
        mint_account.name = name;
        mint_account.supply = 0;
        mint_account.bump = ctx.bumps.mint_account;
        mint_account.delegated_user = None;
        mint_account.delegated_allowance = 0;

        Ok(())
    }
    pub fn mint_to(ctx:Context<MintTo>, amount:u64)->Result<()>{

        let user_ata = &mut ctx.accounts.user_ata;
        let user = &ctx.accounts.user;
        let token_mint = &mut ctx.accounts.token_mint;
        let bump: &MintToBumps = &ctx.bumps;

         // Check if the siger is one of the delegated Signer  if it is delegated signer than check if allowance is greater than or equal to the amount then only mint the token, also subtract the delegated allowance
        
        let signer = &ctx.accounts.signer;


        require!(user_ata.state != ATAState::FREEZED,TokenProgramError::ReceiverAccountFreezed);

        let isDelegatedUser = Some(signer.key()) == token_mint.delegated_user;

        if isDelegatedUser {
            require!(amount <= token_mint.delegated_allowance, TokenProgramError::AllowanceDepleted);
            token_mint.delegated_allowance = token_mint.delegated_allowance.checked_sub(amount).ok_or(TokenProgramError::UnderFlow)?;
        }else if token_mint.mint_authority != signer.key() {
            return err!(TokenProgramError::MintAuthorityRequired);
        }

        // if the user_ata is created for the first time then we need to do some checks 
        if user_ata.amount == 0 && user_ata.mint == Pubkey::default(){
            user_ata.amount = 0;
            user_ata.mint = token_mint.key();
            user_ata.owner = user.key();
            user_ata.bump = bump.user_ata;
            user_ata.state = ATAState::INITIALIZED;
        }

        // ensure that the provided mint belong to the correct mint 
        require_keys_eq!(user_ata.mint, token_mint.key(), TokenProgramError::InvalidMint);

        user_ata.amount = user_ata.amount.checked_add(amount).ok_or(TokenProgramError::Overflow)?;

        token_mint.supply = token_mint.supply.checked_add(amount).ok_or(TokenProgramError::Overflow)?;

        Ok(())
    }


    pub fn delegate_user(ctx:Context<DelegateUser>, amount:u64,permission_type:DelegatePermission)->Result<()>{
        
        let token_mint = &mut ctx.accounts.token_mint;
        let delegated_to = &ctx.accounts.delegated_to;
        let signer = &ctx.accounts.signer;

        match permission_type {
            DelegatePermission::GRANT =>{
                token_mint.delegated_user = Some(delegated_to.key());
                token_mint.delegated_allowance = amount;
            },
            DelegatePermission::REVOKE =>{
                require!(token_mint.delegated_user == Some(delegated_to.key()), TokenProgramError::InvalidDelegatedAccount);

                token_mint.delegated_user = None;
                token_mint.delegated_allowance = 0;
            }
        }
        
        Ok(())
    }

    pub fn transfer(ctx:Context<Transfer>,amount:u64)->Result<()>{

        let token_mint = &ctx.accounts.token_mint;
        let sender = &ctx.accounts.sender;
        let sender_ata = &mut ctx.accounts.sender_ata;
        let receiver_ata = &mut ctx.accounts.receiver_ata;

        require!(sender_ata.state != ATAState::FREEZED, TokenProgramError::SenderAccountFreezed);
        require!(sender_ata.amount >= amount, TokenProgramError::InsufficientBalance);
        require!(receiver_ata.state != ATAState::FREEZED, TokenProgramError::ReceiverAccountFreezed);

        if receiver_ata.mint == Pubkey::default() {
            receiver_ata.owner = ctx.accounts.receiver.key();
            receiver_ata.mint = ctx.accounts.token_mint.key();
            receiver_ata.state = ATAState::INITIALIZED;
            receiver_ata.bump = ctx.bumps.receiver_ata;
            receiver_ata.amount = 0;
        }

        sender_ata.amount = sender_ata.amount.checked_sub(amount).ok_or(TokenProgramError::UnderFlow)?;
        receiver_ata.amount = receiver_ata.amount.checked_add(amount).ok_or(TokenProgramError::Overflow)?;

        Ok(())
    }

    pub fn freeze_account(ctx:Context<FreezeAccount>)->Result<()>{

        let user_ata = &mut ctx.accounts.user_ata;

        user_ata.state = ATAState::FREEZED;

        Ok(())
    }

    pub fn unfreeze_account(ctx: Context<UnFreezeAccount>) -> Result<()> {
        ctx.accounts.user_ata.state = ATAState::INITIALIZED;
        Ok(())
    }

}

#[derive(Accounts)]
pub struct InitializeMint<'info>{
    #[account(mut)]
    pub signer:Signer<'info>,

    #[account(
        init,
        payer = signer,
        seeds = [
            b"mint",
            signer.key().as_ref()
        ],
        bump,
        // 1 byte is for Option
        //  when we serialize a string first 4 bytes for the length and we have keep 50 bytes for string, therefore we can have 50 character 
        space = 8 + 32 + 33 + 1 + 8 + 4 + 50 + 1 + 33 +8

    )]
    pub mint_account : Account<'info, TokenMint>,

    pub system_program : Program<'info, System>,
}

#[derive(Accounts)]
pub struct MintTo<'info>{
    #[account(mut)]
    pub signer: Signer<'info>,

    // This rep the person who created the mint as signer can be the delegate person also
    /// CHECK:
    pub mint_authority : AccountInfo<'info>,

    #[account(
        mut, // Mint supply will be changed
        seeds = [
            b"mint",
            mint_authority.key().as_ref()
        ],
        bump = token_mint.bump
    )]
    pub token_mint : Account<'info,TokenMint>,
    /// CHECK: 
    pub user : AccountInfo<'info>,

    #[account(
        init_if_needed,
        seeds = [
            b"user_ata",
            user.key().as_ref(),
            token_mint.key().as_ref(),
        ],
        payer = signer,
        bump,
        space = 8 + 32 + 8 + 32 + 1 + 1,
        // also need to check if user own this or not 
    )]
    pub user_ata: Account<'info,ATA>,

    pub system_program: Program<'info,System>,
}



// Things to pass
// 1) Token_mint
#[derive(Accounts)]
pub struct DelegateUser<'info>{
    pub signer:Signer<'info>,

    /// CHECK: 
    pub delegated_to: AccountInfo<'info>,

    #[account(
        mut,
        seeds = [
            b"mint",
            signer.key().as_ref()
        ],
        bump = token_mint.bump,
        constraint = token_mint.mint_authority == signer.key()  @TokenProgramError::MintAuthorityRequired
    )]
    pub token_mint : Account<'info, TokenMint>,

}

// Making sure both ata belong to same mint
#[derive(Accounts)]
pub struct Transfer<'info>{
    #[account(mut)]
    pub sender:Signer<'info>,

    // Can't able to create token_mint here using seeds as seeds requires signer.key() and we don't know the owner of the token_mint
    // #[account(
    //     seeds = [
    //         b"mint",
    //         signer.key().as_ref()
    //     ],
    //     bump = token_mint.bump,
    // )]
    pub token_mint : Account<'info, TokenMint>,


    #[account(
        mut,
        seeds = [
            b"user_ata",
            sender.key().as_ref(),
            token_mint.key().as_ref(), 
        ],
        bump = sender_ata.bump,
        constraint = sender_ata.mint == token_mint.key() @TokenProgramError::InvalidMint,
        constraint = sender_ata.owner == sender.key() @TokenProgramError::UnAuthorized,
    )]
    pub sender_ata : Account<'info,ATA>,

    /// CHECK: 
    pub receiver: AccountInfo<'info>,


    #[account(
        init_if_needed,
        payer = sender,
        space = 8+32+8+32+1+1,
        seeds = [
            b"user_ata",
            receiver.key.as_ref(),
            token_mint.key().as_ref(),
        ],
        bump,
    )]
    pub receiver_ata : Account<'info,ATA>,

    pub system_program : Program<'info,System>,

}


#[derive(Accounts)]
pub struct FreezeAccount<'info>{
    pub signer: Signer<'info>,

    /// CHECK: 
    pub mint_authority:AccountInfo<'info>,

    #[account(
        seeds = [
            b"mint",
            mint_authority.key().as_ref() 
        ],
        bump = token_mint.bump,
        constraint = token_mint.freeze_authority == Some(signer.key()) @TokenProgramError::FreezeAuthorityRequired
    )]
    pub token_mint : Account<'info,TokenMint>,

    /// CHECK: 
    pub user: AccountInfo<'info>,

    #[account(
        mut,
        seeds = [
            b"user_ata",
            user.key().as_ref(),
            token_mint.key().as_ref()
        ],
        bump = user_ata.bump,
        constraint = user_ata.mint == token_mint.key() @TokenProgramError::InvalidMint,
    )]
    pub user_ata : Account<'info,ATA>,
}

#[derive(Accounts)]
pub struct UnFreezeAccount<'info>{
    pub signer: Signer<'info>,

    /// CHECK: 
    pub mint_authority:AccountInfo<'info>,

    #[account(
        seeds = [
            b"mint",
            mint_authority.key().as_ref() 
        ],
        bump = token_mint.bump,
        constraint = token_mint.freeze_authority == Some(signer.key()) @TokenProgramError::FreezeAuthorityRequired
    )]
    pub token_mint : Account<'info,TokenMint>,

    /// CHECK: 
    pub user: AccountInfo<'info>,

    #[account(
        mut,
        seeds = [
            b"user_ata",
            user.key().as_ref(),
            token_mint.key().as_ref()
        ],
        bump = user_ata.bump,
        constraint = user_ata.mint == token_mint.key() @TokenProgramError::InvalidMint,
    )]
    pub user_ata : Account<'info,ATA>,
}

#[account]
pub struct TokenMint{
    pub mint_authority: Pubkey,
    pub freeze_authority: Option<Pubkey>,
    pub decimals: u8,
    pub supply: u64,
    pub name: String,
    pub bump: u8,
    pub delegated_user: Option<Pubkey>,
    pub delegated_allowance:u64,
}

// Added PartialEq to allow == comparison
#[derive(Clone, AnchorDeserialize, AnchorSerialize,PartialEq)]
pub enum ATAState{
    INITIALIZED,
    FREEZED
}

#[derive(AnchorDeserialize,AnchorSerialize,Clone,PartialEq)]
pub enum DelegatePermission{
    GRANT,
    REVOKE,
}

#[account]
pub struct ATA{
    pub owner: Pubkey,
    pub amount: u64,
    pub mint:Pubkey,
    pub state: ATAState,
    pub bump:u8,
}


#[error_code]
pub enum TokenProgramError{
    #[msg("mint authority is required")]
    MintAuthorityRequired,

    #[msg("Unauthorized Access")]
    UnAuthorized,

    #[msg("Invalid Mint")]
    InvalidMint,

    #[msg("Overflow")]
    Overflow,

    #[msg("allowance gets depleted")]
    AllowanceDepleted,

    #[msg("UnderFlow")]
    UnderFlow,

    #[msg("Name too long")]
    NameTooLong,

    #[msg("Invalid Delegated Account")]
    InvalidDelegatedAccount,

    #[msg("Insufficient Balance")]
    InsufficientBalance,

    #[msg("Sender Account Freezed")]
    SenderAccountFreezed,

    #[msg("Receiver Account Freezed")]
    ReceiverAccountFreezed,

    #[msg("Require Freeze AUthority")]
    FreezeAuthorityRequired
}



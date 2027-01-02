# MVP Features

This document outlines the features included in the MVP version of the Requests and Offers application.

## Core Features (Delivered)

### 1. Request Management

- Create new requests with title, description, service types
- View request details
- Archive own requests
- Delete own requests

### 2. Offer Management

- Create new offers with title, description, service types
- View offer details
- Archive own offers
- Delete own offers

### 3. Public Listing Views

- Browse all active requests
- Browse all active offers
- Search listings by keyword in their title and description
- Filter listings by all, my own or my organization's

### 4. Contact Information Display

- View contact information for request creators
- View contact information for offer providers
- Contact methods include email and phone (if provided)
- Organization contact information (if applicable)
- View designated organization contact person with role/title

### 5. User Dashboard

- View all own requests and offers
- Quick actions to archive/delete listings
- Simple status indicators (active/archived)

## Upcoming MVP Features

### 6. hREA Completion & Real-time Signals

Milestone: **MVP: hREA Completion & Real-time Signals**

Delivered:

- hREA entity mapping (#1)
- Action hash type safety improvements (#25)

Not delivered:

- Real-time signal integration throughout the application (#12): between members, only messaging sends signals

### 7. Chat System

Milestone: **MVP: Chat System**

Its status is stated in [features 7.1](../features.md#71-messaging-system).

### 8. Exchange Process & Reputation

Milestone: **MVP: Exchange Process & Reputation**

Delivered in part (#90 is still open):

- Interest on a listing, then an agreement, counter-proposals, completion, review and cancellation, mirrored into hREA as agreements, commitments and economic events
- Proposals as cards in conversations
- Reviews with a star rating and on-time and as-agreed flags

Not delivered:

- Aggregated reputation
- Administrator inbox and task management (#52)
- Administrator audit trail (#53)
- Feedback-conditional fulfillment gate

## Future Features (Post-MVP)

These features will be implemented after the MVP:

- Advanced matching algorithms

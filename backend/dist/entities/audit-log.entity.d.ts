export declare class AuditLog {
    id: string;
    actor_id: string;
    action: string;
    entity_type: string;
    entity_id?: string;
    old_values?: Record<string, unknown>;
    new_values?: Record<string, unknown>;
    reason?: string;
    created_at: Date;
}

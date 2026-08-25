import { RegularizationService } from './regularization.service';
import { RegularizationType, RegularizationRequestStatus } from '../entities';
export declare class RegularizationController {
    private readonly regularizationService;
    constructor(regularizationService: RegularizationService);
    submit(req: any, body: {
        date: string;
        type: RegularizationType;
        reason: string;
        expected_check_in?: string;
        expected_check_out?: string;
        leave_type_code?: string;
    }): Promise<{
        success: boolean;
        message: string;
        request: {
            id: string;
            date: string;
            type: RegularizationType;
            status: RegularizationRequestStatus;
        };
    }>;
    getRequests(req: any): Promise<{
        success: boolean;
        data: import("../entities").RegularizationRequest[];
    }>;
    approve(req: any, id: string, body: {
        comment?: string;
    }): Promise<{
        success: boolean;
        message: string;
    }>;
    reject(req: any, id: string, body: {
        comment?: string;
    }): Promise<{
        success: boolean;
        message: string;
    }>;
}
